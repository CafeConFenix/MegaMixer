#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Mega Mixer: enrutador de audio por programa para Windows 10 y 11.

#[cfg(not(windows))]
compile_error!("Mega Mixer solo funciona en Windows 10 y Windows 11.");

mod config;
mod engine;
mod goxlr;
mod midi;
mod model;
mod win;

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mega_core::goxlr::{pct_to_vol255, vol255_to_pct};
use mega_core::midi::{value_to_pct, ButtonEdge, MidiControl, MidiEvent, MidiKind};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent, Wry};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

use config::{Binding, Config, MidiAction, MidiBinding, MidiKindCfg, ParkingCfg};
use model::{GoxlrLive, LearnRequest, Model, Shared, Snapshot, OUT_PREFIX};

pub const SYSTEM_KEY: &str = "app:#system";

/// Apunta errores en %APPDATA%\MegaMixer\mega-mixer.log (útil para depurar en otro PC).
pub fn log(msg: &str) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(config::log_path())
    {
        let _ = writeln!(f, "{secs} {msg}");
    }
}

// ---------- idioma ----------

/// Idioma de la interfaz de Windows: "es" para cualquier variante del español, si no "en".
fn windows_language() -> String {
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    match id & 0x3FF {
        0x0A => "es".into(),
        _ => "en".into(),
    }
}

/// Textos del menú de la bandeja (el resto de la interfaz se traduce en `ui/app.js`).
fn tray_texts(lang: &str) -> [&'static str; 3] {
    match lang {
        "es" => ["Abrir Mega Mixer", "Restablecer salidas de Windows", "Salir"],
        _ => ["Open Mega Mixer", "Reset Windows outputs", "Quit"],
    }
}

// ---------- estado de la aplicación ----------

struct AppState {
    shared: Arc<Shared>,
    engine: Mutex<Option<Sender<engine::Cmd>>>,
    goxlr: Mutex<Option<Sender<goxlr::Cmd>>>,
    midi: Mutex<Option<Sender<midi::Cmd>>>,
    /// Si hay que tener abiertos los controladores MIDI.
    midi_wanted: Arc<AtomicBool>,
    midi_buttons: Mutex<HashMap<MidiControl, ButtonEdge>>,
    tray_items: Mutex<Vec<MenuItem<Wry>>>,
    last_snapshot: Mutex<Option<Snapshot>>,
}

/// Algo que hay que mandar fuera del candado del modelo.
enum Effect {
    Engine(engine::Cmd),
    Goxlr(goxlr::Cmd),
}

impl AppState {
    fn engine(&self, cmd: engine::Cmd) {
        if let Some(tx) = self.engine.lock().unwrap().as_ref() {
            let _ = tx.send(cmd);
        }
    }

    fn goxlr(&self, cmd: goxlr::Cmd) {
        if let Some(tx) = self.goxlr.lock().unwrap().as_ref() {
            let _ = tx.send(cmd);
        }
    }

    fn run(&self, effects: Vec<Effect>) {
        for e in effects {
            match e {
                Effect::Engine(c) => self.engine(c),
                Effect::Goxlr(c) => self.goxlr(c),
            }
        }
    }

    fn model(&self) -> std::sync::MutexGuard<'_, Model> {
        self.shared.model.lock().unwrap()
    }

    /// Abre los controladores MIDI solo si se usan.
    fn update_midi_wanted(&self, m: &Model) {
        let want = m.cfg.midi_enabled && (!m.cfg.midi_bindings.is_empty() || m.midi.learning.is_some());
        self.midi_wanted.store(want, Ordering::Relaxed);
    }

    fn set_tray_language(&self, lang: &str) {
        for (item, text) in self.tray_items.lock().unwrap().iter().zip(tray_texts(lang)) {
            let _ = item.set_text(text);
        }
    }
}

/// Volumen de una fuente (0..=200) o salida (0..=100). Lo usan la interfaz, la GoXLR y el MIDI.
fn apply_volume(m: &mut Model, target: &str, value: u16, out: &mut Vec<Effect>) {
    if let Some(id) = target.strip_prefix(OUT_PREFIX) {
        let value = value.min(100);
        match m.goxlr_channel_of(id) {
            Some(ch) => {
                m.goxlr.volumes.insert(ch.to_string(), value);
                out.push(Effect::Goxlr(goxlr::Cmd::SetVolume(
                    ch.to_string(),
                    pct_to_vol255(value),
                )));
            }
            None => out.push(Effect::Engine(engine::Cmd::SetOutputVolume(id.to_string(), value))),
        }
    } else {
        m.cfg
            .volumes
            .insert(target.to_string(), value.min(mega_core::gain::MAX_FADER));
        m.cfg_dirty = true;
    }
}

fn apply_mute(m: &mut Model, target: &str, mute: bool, out: &mut Vec<Effect>) {
    if let Some(id) = target.strip_prefix(OUT_PREFIX) {
        if let Some(level) = m.out_levels.get_mut(id) {
            level.1 = mute; // se ve al momento; el motor lo confirma enseguida
        }
        out.push(Effect::Engine(engine::Cmd::SetOutputMute(id.to_string(), mute)));
    } else {
        if mute {
            m.cfg.mutes.insert(target.to_string());
        } else {
            m.cfg.mutes.remove(target);
        }
        m.cfg_dirty = true;
    }
}

fn emit_state(app: &AppHandle, only_if_changed: bool) {
    let st = app.state::<AppState>();
    let snap = st.model().snapshot();
    let mut last = st.last_snapshot.lock().unwrap();
    if only_if_changed && last.as_ref() == Some(&snap) {
        return;
    }
    let _ = app.emit("state", &snap);
    *last = Some(snap);
}

/// Tras cualquier cambio: manda los efectos, avisa al motor y repinta.
fn changed(app: &AppHandle, effects: Vec<Effect>) {
    let st = app.state::<AppState>();
    st.run(effects);
    st.engine(engine::Cmd::Refresh);
    emit_state(app, false);
}

/// Modifica el modelo y aplica los cambios.
fn with_model(app: &AppHandle, f: impl FnOnce(&mut Model, &mut Vec<Effect>)) {
    let st = app.state::<AppState>();
    let mut effects = Vec::new();
    {
        let mut m = st.model();
        f(&mut m, &mut effects);
        m.cfg_dirty = true;
        st.update_midi_wanted(&m);
    }
    changed(app, effects);
}

// ---------- comandos que llama la interfaz ----------

#[tauri::command]
fn get_state(st: State<AppState>) -> Snapshot {
    st.model().snapshot()
}

/// Devuelve un código de error traducible si no se puede conectar.
#[tauri::command]
fn connect(app: AppHandle, source: String, output: String) -> Result<(), String> {
    let mut res = Ok(());
    with_model(&app, |m, _| res = m.connect(&source, &output));
    res
}

#[tauri::command]
fn disconnect(app: AppHandle, source: String, output: String) {
    with_model(&app, |m, _| m.disconnect(&source, &output));
}

#[tauri::command]
fn set_volume(app: AppHandle, target: String, value: u16) {
    with_model(&app, |m, fx| apply_volume(m, &target, value, fx));
}

#[tauri::command]
fn set_mute(app: AppHandle, target: String, mute: bool) {
    with_model(&app, |m, fx| apply_mute(m, &target, mute, fx));
}

#[tauri::command]
fn set_monitor(app: AppHandle, on: bool) {
    with_model(&app, |m, _| m.cfg.monitor = on);
}

#[tauri::command]
fn add_output(app: AppHandle, id: String) {
    with_model(&app, |m, _| {
        if !m.cfg.visible_outputs.contains(&id) {
            m.cfg.visible_outputs.push(id);
        }
    });
}

#[tauri::command]
fn remove_output(app: AppHandle, id: String) -> Vec<(String, String)> {
    let mut gone = Vec::new();
    with_model(&app, |m, _| gone = m.remove_output(&id));
    gone
}

#[tauri::command]
fn set_settings(app: AppHandle, start_minimized: bool, autostart: bool, parking: ParkingCfg) {
    let launcher = app.autolaunch();
    let res = if autostart {
        launcher.enable()
    } else {
        launcher.disable()
    };
    if let Err(e) = res {
        log(&format!("autoarranque: {e}"));
    }
    let enabled = launcher.is_enabled().unwrap_or(false);
    with_model(&app, |m, _| {
        m.autostart = enabled;
        m.cfg.start_minimized = start_minimized;
        m.cfg.parking = parking;
    });
}

/// Usar un dispositivo como aparcamiento desde el aviso, con un clic.
#[tauri::command]
fn use_parking_device(app: AppHandle, id: String) {
    with_model(&app, |m, _| m.cfg.parking = ParkingCfg::Device(id));
}

#[tauri::command]
fn set_mic_device(app: AppHandle, id: Option<String>) {
    with_model(&app, |m, _| m.cfg.mic_device = id);
}

#[tauri::command]
fn set_language(app: AppHandle, st: State<AppState>, lang: Option<String>) {
    let effective = lang.clone().unwrap_or_else(|| st.model().system_language.clone());
    st.set_tray_language(&effective);
    with_model(&app, |m, _| m.cfg.language = lang);
}

#[tauri::command]
fn set_goxlr_enabled(app: AppHandle, on: bool) {
    with_model(&app, |m, _| m.cfg.goxlr_enabled = on);
}

#[tauri::command]
fn set_goxlr_binding(app: AppHandle, channel: String, target: Option<String>) {
    with_model(&app, |m, fx| {
        m.cfg.goxlr_bindings.retain(|b| b.channel != channel);
        if let Some(target) = target {
            // Aplica ya la posición actual del fader.
            if let Some(pct) = m.goxlr.volumes.get(&channel).copied() {
                apply_volume(m, &target, pct, fx);
            }
            m.cfg.goxlr_bindings.push(Binding { channel, target });
        }
    });
}

#[tauri::command]
fn set_midi_enabled(app: AppHandle, on: bool) {
    with_model(&app, |m, _| {
        m.cfg.midi_enabled = on;
        if !on {
            m.midi.learning = None;
        }
    });
}

/// Espera a que el usuario mueva un control de su controlador para asignarlo.
#[tauri::command]
fn midi_learn(app: AppHandle, target: String, action: MidiAction) {
    with_model(&app, |m, _| m.midi.learning = Some(LearnRequest { target, action }));
}

#[tauri::command]
fn midi_cancel_learn(app: AppHandle) {
    with_model(&app, |m, _| m.midi.learning = None);
}

#[tauri::command]
fn midi_remove_binding(app: AppHandle, index: usize) {
    with_model(&app, |m, _| {
        if index < m.cfg.midi_bindings.len() {
            m.cfg.midi_bindings.remove(index);
        }
    });
}

#[tauri::command]
fn reset_windows_routing(app: AppHandle) {
    changed(&app, vec![Effect::Engine(engine::Cmd::ResetWindowsRouting)]);
}

#[tauri::command]
fn quit(app: AppHandle) {
    quit_app(&app);
}

// ---------- GoXLR y MIDI ----------

fn on_goxlr(app: &AppHandle, ev: goxlr::Event) {
    let st = app.state::<AppState>();
    let mut fx = Vec::new();
    {
        let mut m = st.model();
        match ev {
            goxlr::Event::Connected(serial) => {
                m.goxlr.connected = true;
                m.goxlr.serial = serial;
            }
            goxlr::Event::Disconnected => m.goxlr = GoxlrLive::default(),
            goxlr::Event::Volumes(vols) => {
                for (ch, raw) in vols {
                    let pct = vol255_to_pct(raw);
                    let moved = m.goxlr.volumes.insert(ch.clone(), pct) != Some(pct);
                    if !moved || !m.cfg.goxlr_enabled {
                        continue;
                    }
                    let targets: Vec<String> = m
                        .cfg
                        .goxlr_bindings
                        .iter()
                        .filter(|b| b.channel == ch)
                        .map(|b| b.target.clone())
                        .collect();
                    for t in targets {
                        apply_volume(&mut m, &t, pct, &mut fx);
                    }
                }
            }
        }
    }
    st.run(fx);
    st.engine(engine::Cmd::Refresh);
    emit_state(app, true);
}

fn on_midi(app: &AppHandle, ev: midi::Event) {
    let st = app.state::<AppState>();
    let mut fx = Vec::new();
    {
        let mut m = st.model();
        match ev {
            midi::Event::Ports(ports) => m.midi.ports = ports,
            midi::Event::Message(ev) => {
                if !m.cfg.midi_enabled {
                    return;
                }
                if !handle_midi_message(&st, &mut m, ev, &mut fx) {
                    return;
                }
            }
        }
        st.update_midi_wanted(&m);
    }
    st.run(fx);
    st.engine(engine::Cmd::Refresh);
    emit_state(app, true);
}

/// Devuelve `true` si el mensaje ha cambiado algo.
fn handle_midi_message(st: &AppState, m: &mut Model, ev: MidiEvent, fx: &mut Vec<Effect>) -> bool {
    let ctl = MidiControl::of(&ev);

    // Modo aprender: el primer control que se mueva (o se pulse) queda asignado.
    if let Some(req) = m.midi.learning.clone() {
        if ev.kind == MidiKind::Note && ev.value == 0 {
            return false; // soltar una tecla no cuenta
        }
        m.cfg
            .midi_bindings
            .retain(|b| !(b.control() == ctl && b.action == req.action));
        m.cfg.midi_bindings.push(MidiBinding {
            kind: match ev.kind {
                MidiKind::Cc => MidiKindCfg::Cc,
                MidiKind::Note => MidiKindCfg::Note,
            },
            channel: ev.channel,
            number: ev.number,
            action: req.action,
            target: req.target,
        });
        m.midi.learning = None;
        m.cfg_dirty = true;
        // Que la pulsación con la que se ha aprendido no cuente como la primera.
        st.midi_buttons.lock().unwrap().entry(ctl).or_default().update(ev.value);
        return true;
    }

    let matching: Vec<MidiBinding> = m
        .cfg
        .midi_bindings
        .iter()
        .filter(|b| b.control().matches(&ev))
        .cloned()
        .collect();
    if matching.is_empty() {
        return false;
    }
    let pressed = st.midi_buttons.lock().unwrap().entry(ctl).or_default().update(ev.value);
    for b in matching {
        match b.action {
            MidiAction::Volume => apply_volume(m, &b.target, value_to_pct(ev.value, 100), fx),
            MidiAction::Mute if pressed => {
                let now = !m.is_muted(&b.target);
                apply_mute(m, &b.target, now, fx);
            }
            MidiAction::Mute => {}
        }
    }
    true
}

// ---------- ventana, bandeja y salida ----------

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn main_visible(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

fn quit_app(app: &AppHandle) {
    let st = app.state::<AppState>();
    let (tx, rx) = mpsc::channel();
    st.engine(engine::Cmd::Shutdown(tx));
    let _ = rx.recv_timeout(Duration::from_secs(3));
    st.goxlr(goxlr::Cmd::Stop);
    if let Some(tx) = st.midi.lock().unwrap().as_ref() {
        let _ = tx.send(midi::Cmd::Stop);
    }
    app.exit(0);
}

fn main() {
    let first_run = !Config::exists();
    let system_language = windows_language();
    let shared = Arc::new(Shared {
        model: Mutex::new(Model {
            cfg: Config::load(),
            system_language: system_language.clone(),
            ..Default::default()
        }),
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .manage(AppState {
            shared: shared.clone(),
            engine: Mutex::new(None),
            goxlr: Mutex::new(None),
            midi: Mutex::new(None),
            midi_wanted: Arc::new(AtomicBool::new(false)),
            midi_buttons: Mutex::new(HashMap::new()),
            tray_items: Mutex::new(Vec::new()),
            last_snapshot: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            connect,
            disconnect,
            set_volume,
            set_mute,
            set_monitor,
            add_output,
            remove_output,
            set_settings,
            use_parking_device,
            set_mic_device,
            set_language,
            set_goxlr_enabled,
            set_goxlr_binding,
            set_midi_enabled,
            midi_learn,
            midi_cancel_learn,
            midi_remove_binding,
            reset_windows_routing,
            quit
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let st = app.state::<AppState>();

            // Primera vez: activar el arranque con Windows.
            let launcher = app.autolaunch();
            if first_run {
                let _ = launcher.enable();
            }
            let (start_minimized, lang) = {
                let mut m = shared.model.lock().unwrap();
                m.autostart = launcher.is_enabled().unwrap_or(false);
                m.cfg_dirty = true;
                st.update_midi_wanted(&m);
                (
                    m.cfg.start_minimized,
                    m.cfg.language.clone().unwrap_or(system_language.clone()),
                )
            };

            // Motor de audio.
            let h = handle.clone();
            let notifier: engine::Notifier = Arc::new(move |n| match n {
                engine::Notify::State => emit_state(&h, true),
                engine::Notify::Meters(levels) => {
                    if main_visible(&h) {
                        let _ = h.emit("meters", levels);
                    }
                }
            });
            *st.engine.lock().unwrap() = Some(engine::spawn(shared.clone(), notifier));

            // GoXLR Utility (si no está, simplemente no aparece conectada).
            let h = handle.clone();
            *st.goxlr.lock().unwrap() = Some(goxlr::spawn(move |ev| on_goxlr(&h, ev)));

            // Controladores MIDI de cualquier marca.
            let h = handle.clone();
            let midi_handler: midi::Handler = Arc::new(move |ev| on_midi(&h, ev));
            *st.midi.lock().unwrap() = Some(midi::spawn(st.midi_wanted.clone(), midi_handler));

            // Bandeja del sistema.
            let [t_show, t_reset, t_quit] = tray_texts(&lang);
            let show = MenuItem::with_id(app, "show", t_show, true, None::<&str>)?;
            let reset = MenuItem::with_id(app, "reset", t_reset, true, None::<&str>)?;
            let exit = MenuItem::with_id(app, "quit", t_quit, true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&show, &reset, &sep, &exit])?;
            *st.tray_items.lock().unwrap() = vec![show.clone(), reset.clone(), exit.clone()];
            #[allow(deprecated)]
            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().cloned().expect("icono"))
                .tooltip("Mega Mixer")
                .menu(&menu)
                .menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "show" => show_main(app),
                    "reset" => app.state::<AppState>().engine(engine::Cmd::ResetWindowsRouting),
                    "quit" => quit_app(app),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = e
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;

            let launched_by_windows = std::env::args().any(|a| a == "--minimized");
            if !(launched_by_windows && start_minimized) {
                show_main(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Cerrar la ventana la esconde en la bandeja; para salir, menú de la bandeja → Salir.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error al arrancar Mega Mixer");
}
