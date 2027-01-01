#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Mega Mixer: enrutador de audio por programa para Windows 10 y 11.

#[cfg(not(windows))]
compile_error!("Mega Mixer solo funciona en Windows 10 y Windows 11.");

mod config;
mod engine;
mod fx;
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
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindowBuilder, WindowEvent, Wry};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_opener::OpenerExt;

use config::{Binding, Config, Hotkey, HotkeyAction, MidiAction, MidiBinding, MidiKindCfg, ParkingCfg};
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
struct TrayTexts {
    show: &'static str,
    compact: &'static str,
    full: &'static str,
    scenes: &'static str,
    reset: &'static str,
    quit: &'static str,
}

fn tray_texts(lang: &str) -> TrayTexts {
    match lang {
        "es" => TrayTexts {
            show: "Abrir Mega Mixer",
            compact: "Vista compacta",
            full: "Vista completa",
            scenes: "Escenas",
            reset: "Restablecer salidas de Windows",
            quit: "Salir",
        },
        _ => TrayTexts {
            show: "Open Mega Mixer",
            compact: "Compact view",
            full: "Full view",
            scenes: "Scenes",
            reset: "Reset Windows outputs",
            quit: "Quit",
        },
    }
}

/// Construye (o reconstruye) el menú de la bandeja con las escenas actuales.
fn build_tray_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let (lang, scenes, compact) = {
        let st = app.state::<AppState>();
        let m = st.model();
        (
            m.cfg.language.clone().unwrap_or_else(|| m.system_language.clone()),
            m.cfg.scenes.iter().map(|s| s.name.clone()).collect::<Vec<_>>(),
            m.cfg.compact,
        )
    };
    let t = tray_texts(&lang);
    let show = MenuItem::with_id(app, "show", t.show, true, None::<&str>)?;
    let view = MenuItem::with_id(
        app,
        "compact",
        if compact { t.full } else { t.compact },
        true,
        None::<&str>,
    )?;
    let reset = MenuItem::with_id(app, "reset", t.reset, true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "quit", t.quit, true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &view])?;
    if !scenes.is_empty() {
        let items: Vec<MenuItem<Wry>> = scenes
            .iter()
            .enumerate()
            .map(|(i, n)| MenuItem::with_id(app, format!("scene:{i}"), n, true, None::<&str>))
            .collect::<tauri::Result<_>>()?;
        let refs: Vec<&dyn tauri::menu::IsMenuItem<Wry>> =
            items.iter().map(|i| i as &dyn tauri::menu::IsMenuItem<Wry>).collect();
        let sub = Submenu::with_items(app, t.scenes, true, &refs)?;
        menu.append(&sub)?;
    }
    menu.append(&sep1)?;
    menu.append(&reset)?;
    menu.append(&sep2)?;
    menu.append(&exit)?;
    Ok(menu)
}

fn rebuild_tray(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id("main") {
        match build_tray_menu(app) {
            Ok(menu) => {
                let _ = tray.set_menu(Some(menu));
            }
            Err(e) => log(&format!("menú de la bandeja: {e}")),
        }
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
    /// Atajo registrado (id) → qué hace.
    hotkeys: Mutex<Vec<(u32, HotkeyAction)>>,
    last_snapshot: Mutex<Option<Snapshot>>,
}

/// Algo que hay que mandar fuera del candado del modelo.
enum Effect {
    Engine(engine::Cmd),
    Goxlr(goxlr::Cmd),
}

impl AppState {
    fn engine(&self, cmd: engine::Cmd) {
        if let Some(tx) = self.engine.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
            let _ = tx.send(cmd);
        }
    }

    fn goxlr(&self, cmd: goxlr::Cmd) {
        if let Some(tx) = self.goxlr.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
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
        self.shared.model.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Abre los controladores MIDI solo si se usan.
    fn update_midi_wanted(&self, m: &Model) {
        let want = m.cfg.midi_enabled && (!m.cfg.midi_bindings.is_empty() || m.midi.learning.is_some());
        self.midi_wanted.store(want, Ordering::Relaxed);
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
    let mut last = st.last_snapshot.lock().unwrap_or_else(|p| p.into_inner());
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

/// Orden de programas y salidas (arrastrados por el usuario).
#[tauri::command]
fn set_order(app: AppHandle, order: Vec<String>) {
    let mut seen = std::collections::HashSet::new();
    let order: Vec<String> = order.into_iter().filter(|k| seen.insert(k.clone())).collect();
    with_model(&app, |m, _| m.cfg.order = order);
}

#[tauri::command]
fn set_link_level(app: AppHandle, source: String, output: String, value: u16) {
    with_model(&app, |m, _| m.set_link_level(&source, &output, value));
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
    if autostart {
        fix_startup_approved();
    }
    std::thread::spawn(move || startup_shortcut(autostart));
    let enabled = launcher.is_enabled().unwrap_or(false);
    with_model(&app, |m, _| {
        m.autostart = enabled;
        m.cfg.autostart_wanted = autostart;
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
fn set_language(app: AppHandle, lang: Option<String>) {
    with_model(&app, |m, _| m.cfg.language = lang);
    rebuild_tray(&app);
}

// ---------- escenas ----------

#[tauri::command]
fn save_scene(app: AppHandle, name: String) {
    let name = name.trim().to_string();
    if name.is_empty() {
        return;
    }
    with_model(&app, |m, _| m.cfg.save_scene(&name));
    rebuild_tray(&app);
}

#[tauri::command]
fn apply_scene(app: AppHandle, name: String) {
    with_model(&app, |m, _| {
        m.cfg.apply_scene(&name);
    });
}

#[tauri::command]
fn delete_scene(app: AppHandle, name: String) {
    with_model(&app, |m, _| m.cfg.scenes.retain(|s| s.name != name));
    rebuild_tray(&app);
}

// ---------- efectos VST3 ----------

/// Busca los plugins instalados (en un hilo: recorrer carpetas y abrirlos puede tardar).
#[tauri::command]
fn fx_scan(app: AppHandle) {
    let folders = {
        let st = app.state::<AppState>();
        let mut m = st.model();
        if m.fx_scanning {
            return;
        }
        m.fx_scanning = true;
        m.cfg.fx_folders.clone()
    };
    emit_state(&app, false);
    std::thread::spawn(move || {
        let extra: Vec<std::path::PathBuf> = folders.iter().map(std::path::PathBuf::from).collect();
        let found = mega_fx::scan(&extra);
        {
            let st = app.state::<AppState>();
            let mut m = st.model();
            m.fx_catalog = found;
            m.fx_scanning = false;
            m.fx_scanned = true;
        }
        emit_state(&app, false);
    });
}

#[tauri::command]
fn fx_add(app: AppHandle, target: String, path: String, class_id: String, name: String) {
    with_model(&app, |m, _| {
        m.cfg.add_fx(&target, &path, &class_id, &name);
    });
}

#[tauri::command]
fn fx_remove(app: AppHandle, uid: u64) {
    with_model(&app, |m, _| m.cfg.remove_fx(uid));
}

#[tauri::command]
fn fx_move(app: AppHandle, uid: u64, dir: i32) {
    with_model(&app, |m, _| m.cfg.move_fx(uid, dir));
}

#[tauri::command]
fn fx_bypass(app: AppHandle, uid: u64, on: bool) {
    with_model(&app, |m, _| {
        m.fx_hold.remove(&uid);
        if let Some(s) = m.cfg.fx_slot_mut(uid) {
            s.bypass = on;
        }
    });
}

/// Abre la ventana del propio plugin (sus mandos). Su estado se guarda solo más tarde.
#[tauri::command]
async fn fx_open(app: AppHandle, uid: u64) -> Result<(), String> {
    let host = app.state::<AppState>().shared.fx_host();
    app.state::<AppState>().model().fx_opened.push(uid);
    let r = tauri::async_runtime::spawn_blocking(move || host.open_editor(uid))
        .await
        .map_err(|e| e.to_string())?;
    if let Err(e) = &r {
        log(&format!("editor del plugin {uid}: {e}"));
    }
    r
}

#[tauri::command]
fn fx_set_folders(app: AppHandle, folders: Vec<String>) {
    with_model(&app, |m, _| {
        m.cfg.fx_folders = folders
            .into_iter()
            .map(|f| f.trim().to_string())
            .filter(|f| !f.is_empty())
            .collect();
        m.fx_scanned = false;
    });
}

// ---------- atajos de teclado globales ----------

#[tauri::command]
fn set_hotkeys(app: AppHandle, hotkeys: Vec<Hotkey>) {
    with_model(&app, |m, _| m.cfg.hotkeys = hotkeys);
    register_hotkeys(&app);
    emit_state(&app, false);
}

/// Registra en Windows los atajos guardados. Los que ya usa otro programa se marcan como error.
fn register_hotkeys(app: &AppHandle) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let st = app.state::<AppState>();
    let hotkeys = st.model().cfg.hotkeys.clone();
    let mut map = Vec::new();
    let mut errors = Vec::new();
    for hk in hotkeys {
        match hk.keys.parse::<Shortcut>() {
            Ok(sc) => match gs.register(sc) {
                Ok(()) => map.push((sc.id(), hk.action)),
                Err(e) => {
                    log(&format!("atajo {}: {e}", hk.keys));
                    errors.push(hk.keys);
                }
            },
            Err(_) => errors.push(hk.keys),
        }
    }
    *st.hotkeys.lock().unwrap_or_else(|p| p.into_inner()) = map;
    st.model().hotkey_errors = errors;
}

const HOTKEY_STEP: u16 = 5;

fn on_hotkey(app: &AppHandle, id: u32) {
    let st = app.state::<AppState>();
    let action = st
        .hotkeys
        .lock()
        .unwrap()
        .iter()
        .find(|(i, _)| *i == id)
        .map(|(_, a)| a.clone());
    let Some(action) = action else { return };
    match action {
        HotkeyAction::ToggleWindow => {
            if main_visible(app) {
                hide_main(app);
            } else {
                show_main(app);
            }
        }
        HotkeyAction::Scene { name } => with_model(app, |m, _| {
            m.cfg.apply_scene(&name);
        }),
        HotkeyAction::ToggleMute { target } => with_model(app, |m, fx| {
            let now = !m.is_muted(&target);
            apply_mute(m, &target, now, fx);
        }),
        HotkeyAction::VolumeUp { target } => with_model(app, |m, fx| {
            let max = if target.starts_with(OUT_PREFIX) {
                100
            } else {
                mega_core::gain::MAX_FADER
            };
            let v = (m.current_volume(&target) + HOTKEY_STEP).min(max);
            apply_volume(m, &target, v, fx);
        }),
        HotkeyAction::VolumeDown { target } => with_model(app, |m, fx| {
            let v = m.current_volume(&target).saturating_sub(HOTKEY_STEP);
            apply_volume(m, &target, v, fx);
        }),
    }
}

// ---------- micrófono, vista, actualizaciones, diagnóstico ----------

#[tauri::command]
fn set_mic_fx(app: AppHandle, denoise: bool, gate: bool) {
    with_model(&app, |m, _| {
        m.cfg.mic_denoise = denoise;
        m.cfg.mic_gate = gate;
    });
}

const FULL_SIZE: (f64, f64) = (1120.0, 940.0);
const COMPACT_HEIGHT: f64 = 470.0;

fn apply_window_size(app: &AppHandle, compact: bool) {
    if let Some(w) = app.get_webview_window("main") {
        let width = w
            .inner_size()
            .ok()
            .zip(w.scale_factor().ok())
            .map(|(s, f)| s.width as f64 / f)
            .unwrap_or(FULL_SIZE.0);
        let height = if compact { COMPACT_HEIGHT } else { FULL_SIZE.1 };
        let _ = w.set_size(tauri::LogicalSize::new(width, height));
    }
}

#[tauri::command]
fn set_compact(app: AppHandle, on: bool) {
    with_model(&app, |m, _| m.cfg.compact = on);
    apply_window_size(&app, on);
    rebuild_tray(&app);
}

#[tauri::command]
fn set_check_updates(app: AppHandle, on: bool) {
    with_model(&app, |m, _| m.cfg.check_updates = on);
}

/// Abre una página en el navegador (solo enlaces https).
#[tauri::command]
fn open_url(app: AppHandle, url: String) {
    if url.starts_with("https://") {
        if let Err(e) = app.opener().open_url(url, None::<&str>) {
            log(&format!("abrir enlace: {e}"));
        }
    }
}

/// Informe para pegar en un issue de GitHub: versión, Windows, dispositivos, ajustes y registro.
#[tauri::command]
fn get_diagnostics(st: State<AppState>) -> String {
    use std::fmt::Write as _;
    let m = st.model();
    let mut s = String::new();
    let _ = writeln!(
        s,
        "Mega Mixer {} ({})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH
    );
    let _ = writeln!(s, "{}", win::info::windows_version());
    let _ = writeln!(
        s,
        "Language: {} (Windows: {})",
        m.cfg.language.as_deref().unwrap_or("auto"),
        m.system_language
    );
    let _ = writeln!(s, "\nOutputs:");
    for d in &m.outputs {
        let _ = writeln!(s, "- {}{}", d.name, if d.is_default { " [default]" } else { "" });
    }
    let _ = writeln!(s, "\nInputs:");
    for d in &m.inputs {
        let _ = writeln!(s, "- {}{}", d.name, if d.is_default { " [default]" } else { "" });
    }
    let parking = match &m.cfg.parking {
        ParkingCfg::None => "none".to_string(),
        ParkingCfg::MuteSession => "mute_session".to_string(),
        ParkingCfg::Device(id) => format!("device: {}", m.output_name(id).unwrap_or_else(|| id.clone())),
    };
    let _ = writeln!(s, "\nParking: {parking}");
    let _ = writeln!(
        s,
        "Apps: {} · Cables: {} · Mic monitor: {} · Denoise: {} · Gate: {}",
        m.apps.len(),
        m.cfg.links.len(),
        m.cfg.monitor,
        m.cfg.mic_denoise,
        m.cfg.mic_gate
    );
    let _ = writeln!(
        s,
        "GoXLR: {} · MIDI: {} ({} ports, {} bindings) · Hotkeys: {} · Scenes: {}",
        if m.goxlr.connected {
            "connected"
        } else {
            "not connected"
        },
        m.cfg.midi_enabled,
        m.midi.ports.len(),
        m.cfg.midi_bindings.len(),
        m.cfg.hotkeys.len(),
        m.cfg.scenes.len()
    );
    let _ = writeln!(s, "\nRouting (what Mega Mixer asked for vs. what Windows does):");
    if m.routing.is_empty() {
        let _ = writeln!(s, "- (nothing yet)");
    }
    for l in &m.routing {
        let _ = writeln!(s, "- {l}");
    }
    if m.goxlr.connected {
        let _ = writeln!(s, "GoXLR faders: {:?}", m.goxlr.volumes);
    }
    let codes: Vec<&str> = m.warnings.iter().map(|w| w.code).collect();
    let _ = writeln!(
        s,
        "Warnings: {}",
        if codes.is_empty() {
            "none".into()
        } else {
            codes.join(", ")
        }
    );
    drop(m);
    let log = std::fs::read_to_string(config::log_path()).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    let tail = &lines[lines.len().saturating_sub(40)..];
    let _ = writeln!(s, "\nLog (last {} lines):", tail.len());
    for l in tail {
        let _ = writeln!(s, "{l}");
    }
    s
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
            goxlr::Event::Muted(set) => m.goxlr.muted = set,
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
        st.midi_buttons
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(ctl)
            .or_default()
            .update(ev.value);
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
    let pressed = st
        .midi_buttons
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .entry(ctl)
        .or_default()
        .update(ev.value);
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

/// La ventana solo existe mientras se ve: al cerrarla se destruye (con su WebView2, que es lo que más
/// memoria gasta) y esta función la vuelve a crear desde la configuración.
fn create_main(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    let cfg = app.config().app.windows.first()?.clone();
    match WebviewWindowBuilder::from_config(app, &cfg).and_then(|b| b.build()) {
        Ok(w) => Some(w),
        Err(e) => {
            log(&format!("no se pudo crear la ventana: {e}"));
            None
        }
    }
}

fn show_main(app: &AppHandle) {
    let existing = app.get_webview_window("main");
    let fresh = existing.is_none();
    let Some(w) = existing.or_else(|| create_main(app)) else {
        return;
    };
    if fresh && app.state::<AppState>().model().cfg.compact {
        apply_window_size(app, true);
    }
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
    set_ui_visible(app, true);
}

/// Cierra (destruye) la ventana; el programa sigue en la bandeja.
fn hide_main(app: &AppHandle) {
    set_ui_visible(app, false);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.close();
    }
}

/// Avisa al motor de si la ventana se ve. Escondida, el motor deja de medir y baja el ritmo.
fn set_ui_visible(app: &AppHandle, visible: bool) {
    let st = app.state::<AppState>();
    let was = st.shared.ui_visible.swap(visible, Ordering::Relaxed);
    if visible && !was {
        st.engine(engine::Cmd::Refresh); // pinta el estado al momento
    }
}

fn main_visible(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

/// Windows guarda aparte si el usuario desactivó un programa de inicio (Administrador de tareas →
/// Inicio): aunque la entrada exista, no arranca. Se vuelve a marcar como activada.
fn fix_startup_approved() {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const NO_WINDOW: u32 = 0x0800_0000;
    const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    let Some(exe) = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
    else {
        return;
    };
    let Ok(out) = Command::new("reg")
        .args(["query", RUN])
        .creation_flags(NO_WINDOW)
        .output()
    else {
        return;
    };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some(i) = line.find("REG_SZ") else { continue };
        let (name, data) = (line[..i].trim(), line[i + 6..].to_lowercase());
        if name.is_empty() || !data.contains(&exe) {
            continue;
        }
        let _ = Command::new("reg")
            .args([
                "add",
                APPROVED,
                "/v",
                name,
                "/t",
                "REG_BINARY",
                "/d",
                "020000000000000000000000",
                "/f",
            ])
            .creation_flags(NO_WINDOW)
            .output();
    }
}

/// Segunda vía de arranque con Windows: un acceso directo en la carpeta Inicio. No depende de la clave
/// del registro ni de lo que marque el Administrador de tareas, así que si una falla la otra funciona.
fn startup_shortcut(on: bool) {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const NO_WINDOW: u32 = 0x0800_0000;
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return;
    };
    let lnk = std::path::Path::new(&appdata).join(r"Microsoft\Windows\Start Menu\Programs\Startup\Mega Mixer.lnk");
    if !on {
        let _ = std::fs::remove_file(&lnk);
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let q = |p: &std::path::Path| p.to_string_lossy().replace('\'', "''");
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.Arguments='--minimized';\
         $s.WorkingDirectory='{}';$s.Save()",
        q(&lnk),
        q(&exe),
        q(&dir)
    );
    let ok = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .creation_flags(NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !ok {
        log("no se pudo crear el acceso directo de inicio");
    }
}

fn quit_app(app: &AppHandle) {
    let st = app.state::<AppState>();
    let (tx, rx) = mpsc::channel();
    st.engine(engine::Cmd::Shutdown(tx));
    let _ = rx.recv_timeout(Duration::from_secs(3));
    st.goxlr(goxlr::Cmd::Stop);
    if let Some(tx) = st.midi.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
        let _ = tx.send(midi::Cmd::Stop);
    }
    Config::guard_end();
    app.exit(0);
}

fn main() {
    let first_run = !Config::exists();
    let system_language = windows_language();
    // Cualquier fallo interno queda en el registro (así se puede saber qué pasó sin depurar nada).
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        log(&format!("fallo interno en {place}: {msg}"));
        default_hook(info);
    }));
    let mut cfg = Config::load();
    // Versiones antiguas dejaron plugins guardados como desactivados sin que el usuario lo pidiera:
    // una sola vez se vuelven a activar para que carguen y suenen solos al arrancar.
    let migrated = cfg.fx_fix < 1;
    if migrated {
        for s in cfg.fx.values_mut().flatten() {
            s.bypass = false;
        }
        cfg.fx_fix = 1;
    }
    // Si la última vez se cerró de golpe, un plugin pudo ser la causa: arrancan todos desactivados.
    let fx_safe = Config::guard_start() && cfg.fx.values().flatten().any(|s| !s.bypass);
    let fx_hold: std::collections::BTreeSet<u64> = if fx_safe {
        cfg.fx.values().flatten().filter(|s| !s.bypass).map(|s| s.uid).collect()
    } else {
        Default::default()
    };
    let shared = Arc::new(Shared {
        ui_visible: AtomicBool::new(false),
        fx_host: std::sync::OnceLock::new(),
        model: Mutex::new(Model {
            cfg,
            fx_safe,
            fx_hold,
            cfg_dirty: migrated,
            system_language: system_language.clone(),
            ..Default::default()
        }),
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // Si Windows lanza dos entradas de inicio a la vez, la segunda no debe abrir la ventana.
            if !args.iter().any(|a| a == "--minimized") {
                show_main(app);
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        on_hotkey(app, shortcut.id());
                    }
                })
                .build(),
        )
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
            hotkeys: Mutex::new(Vec::new()),
            last_snapshot: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            connect,
            disconnect,
            set_link_level,
            set_order,
            fx_scan,
            fx_add,
            fx_remove,
            fx_move,
            fx_bypass,
            fx_open,
            fx_set_folders,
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
            save_scene,
            apply_scene,
            delete_scene,
            set_hotkeys,
            set_mic_fx,
            set_compact,
            set_check_updates,
            open_url,
            get_diagnostics,
            reset_windows_routing,
            quit
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let st = app.state::<AppState>();

            // Primera vez: activar el arranque con Windows.
            let launcher = app.autolaunch();
            // Se registra de nuevo en cada inicio: así sigue valiendo si cambia la carpeta de instalación
            // o si algo borró la entrada, y se corrige que Windows la tenga marcada como desactivada.
            let wanted = first_run
                || shared
                    .model
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .cfg
                    .autostart_wanted;
            if wanted {
                if let Err(e) = launcher.enable() {
                    log(&format!("autoarranque: {e}"));
                }
                fix_startup_approved();
            }
            std::thread::spawn(move || startup_shortcut(wanted));
            log(&format!(
                "arranque: args={:?} autoarranque={}",
                std::env::args().skip(1).collect::<Vec<_>>(),
                launcher.is_enabled().unwrap_or(false)
            ));
            let (start_minimized, compact) = {
                let mut m = shared.model.lock().unwrap_or_else(|p| p.into_inner());
                m.autostart = launcher.is_enabled().unwrap_or(false);
                m.cfg_dirty = true;
                st.update_midi_wanted(&m);
                (m.cfg.start_minimized, m.cfg.compact)
            };

            // Motor de audio.
            let h = handle.clone();
            let notifier: engine::Notifier = Arc::new(move |n| match n {
                engine::Notify::State => emit_state(&h, true),
                engine::Notify::Meters(levels) => {
                    let _ = h.emit("meters", levels);
                }
            });
            *st.engine.lock().unwrap_or_else(|p| p.into_inner()) = Some(engine::spawn(shared.clone(), notifier));

            // GoXLR Utility (si no está, simplemente no aparece conectada).
            let h = handle.clone();
            *st.goxlr.lock().unwrap_or_else(|p| p.into_inner()) = Some(goxlr::spawn(move |ev| on_goxlr(&h, ev)));

            // Controladores MIDI de cualquier marca.
            let h = handle.clone();
            let midi_handler: midi::Handler = Arc::new(move |ev| on_midi(&h, ev));
            *st.midi.lock().unwrap_or_else(|p| p.into_inner()) =
                Some(midi::spawn(st.midi_wanted.clone(), midi_handler));

            // Atajos de teclado globales.
            register_hotkeys(&handle);

            // Bandeja del sistema.
            let menu = build_tray_menu(&handle)?;
            #[allow(deprecated)]
            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().cloned().expect("icono"))
                .tooltip("Mega Mixer")
                .menu(&menu)
                .menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "show" => show_main(app),
                    "compact" => {
                        let now = !app.state::<AppState>().model().cfg.compact;
                        set_compact(app.clone(), now);
                        show_main(app);
                    }
                    "reset" => app.state::<AppState>().engine(engine::Cmd::ResetWindowsRouting),
                    "quit" => quit_app(app),
                    id => {
                        if let Some(i) = id.strip_prefix("scene:").and_then(|i| i.parse::<usize>().ok()) {
                            let name = app
                                .state::<AppState>()
                                .model()
                                .cfg
                                .scenes
                                .get(i)
                                .map(|s| s.name.clone());
                            if let Some(name) = name {
                                apply_scene(app.clone(), name);
                            }
                        }
                    }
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

            if compact {
                apply_window_size(&handle, true);
            }
            let launched_by_windows = std::env::args().any(|a| a == "--minimized");
            if !(launched_by_windows && start_minimized) {
                show_main(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Cerrar la ventana la destruye y el programa sigue en la bandeja; para salir, menú de la bandeja → Salir.
            match event {
                WindowEvent::CloseRequested { .. } => set_ui_visible(window.app_handle(), false),
                // Minimizar no esconde la ventana, pero tampoco hace falta pintar nada.
                WindowEvent::Resized(_) => {
                    let seen = window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false);
                    set_ui_visible(window.app_handle(), seen);
                }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("error al arrancar Mega Mixer")
        .run(|_app, event| {
            // Sin ventana el programa sigue vivo en la bandeja; solo `quit_app` lo cierra (con código).
            match event {
                RunEvent::ExitRequested { api, code, .. } => {
                    if code.is_none() {
                        api.prevent_exit();
                    }
                }
                RunEvent::Exit => Config::guard_end(),
                _ => {}
            }
        });
}
