#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Mega Mixer: enrutador de audio por programa para Windows 11.

#[cfg(not(windows))]
compile_error!("Mega Mixer solo funciona en Windows 10 (2004+) y Windows 11.");

mod config;
mod engine;
mod goxlr;
mod model;
mod win;

use std::io::Write;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mega_core::goxlr::{pct_to_vol255, vol255_to_pct};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

use config::{Binding, Config, ParkingCfg};
use model::{GoxlrLive, Model, Shared, Snapshot, OUT_PREFIX};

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

struct AppState {
    shared: Arc<Shared>,
    engine: Mutex<Option<Sender<engine::Cmd>>>,
    goxlr: Mutex<Option<Sender<goxlr::Cmd>>>,
    last_snapshot: Mutex<Option<Snapshot>>,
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

    fn model(&self) -> std::sync::MutexGuard<'_, Model> {
        self.shared.model.lock().unwrap()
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

/// Tras cualquier cambio desde la interfaz: avisa al motor y repinta.
fn changed(app: &AppHandle) {
    let st = app.state::<AppState>();
    st.engine(engine::Cmd::Refresh);
    emit_state(app, false);
}

// ---------- comandos que llama la interfaz ----------

#[tauri::command]
fn get_state(st: State<AppState>) -> Snapshot {
    st.model().snapshot()
}

#[tauri::command]
fn connect(app: AppHandle, st: State<AppState>, source: String, output: String) -> Result<(), String> {
    {
        let mut m = st.model();
        m.connect(&source, &output)?;
        m.cfg_dirty = true;
    }
    changed(&app);
    Ok(())
}

#[tauri::command]
fn disconnect(app: AppHandle, st: State<AppState>, source: String, output: String) {
    {
        let mut m = st.model();
        m.disconnect(&source, &output);
        m.cfg_dirty = true;
    }
    changed(&app);
}

#[tauri::command]
fn set_volume(app: AppHandle, st: State<AppState>, target: String, value: u16) {
    if let Some(id) = target.strip_prefix(OUT_PREFIX) {
        let channel = st.model().goxlr_channel_of(id);
        match channel {
            Some(ch) => {
                st.model().goxlr.volumes.insert(ch.to_string(), value.min(100));
                st.goxlr(goxlr::Cmd::SetVolume(ch.to_string(), pct_to_vol255(value)));
            }
            None => st.engine(engine::Cmd::SetOutputVolume(id.to_string(), value.min(100))),
        }
    } else {
        let mut m = st.model();
        m.cfg.volumes.insert(target, value.min(mega_core::gain::MAX_FADER));
        m.cfg_dirty = true;
    }
    changed(&app);
}

#[tauri::command]
fn set_mute(app: AppHandle, st: State<AppState>, target: String, mute: bool) {
    if let Some(id) = target.strip_prefix(OUT_PREFIX) {
        st.engine(engine::Cmd::SetOutputMute(id.to_string(), mute));
    } else {
        let mut m = st.model();
        if mute {
            m.cfg.mutes.insert(target);
        } else {
            m.cfg.mutes.remove(&target);
        }
        m.cfg_dirty = true;
    }
    changed(&app);
}

#[tauri::command]
fn set_monitor(app: AppHandle, st: State<AppState>, on: bool) {
    {
        let mut m = st.model();
        m.cfg.monitor = on;
        m.cfg_dirty = true;
    }
    changed(&app);
}

#[tauri::command]
fn add_output(app: AppHandle, st: State<AppState>, id: String) {
    {
        let mut m = st.model();
        if !m.cfg.visible_outputs.contains(&id) {
            m.cfg.visible_outputs.push(id);
            m.cfg_dirty = true;
        }
    }
    changed(&app);
}

#[tauri::command]
fn remove_output(app: AppHandle, st: State<AppState>, id: String) -> Vec<(String, String)> {
    let gone = {
        let mut m = st.model();
        m.cfg_dirty = true;
        m.remove_output(&id)
    };
    changed(&app);
    gone
}

#[tauri::command]
fn set_settings(
    app: AppHandle,
    st: State<AppState>,
    start_minimized: bool,
    autostart: bool,
    parking: ParkingCfg,
) -> Result<(), String> {
    let launcher = app.autolaunch();
    let res = if autostart {
        launcher.enable()
    } else {
        launcher.disable()
    };
    if let Err(e) = res {
        log(&format!("autoarranque: {e}"));
    }
    {
        let mut m = st.model();
        m.autostart = launcher.is_enabled().unwrap_or(false);
        m.cfg.start_minimized = start_minimized;
        m.cfg.parking = parking;
        m.cfg_dirty = true;
    }
    changed(&app);
    Ok(())
}

#[tauri::command]
fn set_mic_device(app: AppHandle, st: State<AppState>, id: Option<String>) {
    {
        let mut m = st.model();
        m.cfg.mic_device = id;
        m.cfg_dirty = true;
    }
    changed(&app);
}

#[tauri::command]
fn set_goxlr_enabled(app: AppHandle, st: State<AppState>, on: bool) {
    {
        let mut m = st.model();
        m.cfg.goxlr_enabled = on;
        m.cfg_dirty = true;
    }
    changed(&app);
}

#[tauri::command]
fn set_goxlr_binding(app: AppHandle, st: State<AppState>, channel: String, target: Option<String>) {
    {
        let mut m = st.model();
        m.cfg.goxlr_bindings.retain(|b| b.channel != channel);
        if let Some(target) = target {
            // Aplica ya la posición actual del fader.
            if let Some(pct) = m.goxlr.volumes.get(&channel).copied() {
                if let Some(id) = target.strip_prefix(OUT_PREFIX) {
                    st.engine(engine::Cmd::SetOutputVolume(id.to_string(), pct));
                } else {
                    m.cfg.volumes.insert(target.clone(), pct);
                }
            }
            m.cfg.goxlr_bindings.push(Binding { channel, target });
        }
        m.cfg_dirty = true;
    }
    changed(&app);
}

#[tauri::command]
fn reset_windows_routing(app: AppHandle, st: State<AppState>) {
    st.engine(engine::Cmd::ResetWindowsRouting);
    changed(&app);
}

#[tauri::command]
fn quit(app: AppHandle) {
    quit_app(&app);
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
    app.exit(0);
}

fn on_goxlr(app: &AppHandle, ev: goxlr::Event) {
    let st = app.state::<AppState>();
    let mut cmds = Vec::new();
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
                        if let Some(id) = t.strip_prefix(OUT_PREFIX) {
                            cmds.push(engine::Cmd::SetOutputVolume(id.to_string(), pct));
                        } else {
                            m.cfg.volumes.insert(t, pct);
                            m.cfg_dirty = true;
                        }
                    }
                }
            }
        }
    }
    for c in cmds {
        st.engine(c);
    }
    st.engine(engine::Cmd::Refresh);
    emit_state(app, true);
}

fn main() {
    let first_run = !Config::exists();
    let shared = Arc::new(Shared {
        model: Mutex::new(Model {
            cfg: Config::load(),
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
            set_mic_device,
            set_goxlr_enabled,
            set_goxlr_binding,
            reset_windows_routing,
            quit
        ])
        .setup(move |app| {
            let handle = app.handle().clone();

            // Primera vez: activar el arranque con Windows.
            let launcher = app.autolaunch();
            if first_run {
                let _ = launcher.enable();
            }
            let start_minimized = {
                let mut m = shared.model.lock().unwrap();
                m.autostart = launcher.is_enabled().unwrap_or(false);
                m.cfg_dirty = true;
                m.cfg.start_minimized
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
            let tx = engine::spawn(shared.clone(), notifier);
            *app.state::<AppState>().engine.lock().unwrap() = Some(tx);

            // GoXLR Utility.
            let h = handle.clone();
            let gtx = goxlr::spawn(move |ev| on_goxlr(&h, ev));
            *app.state::<AppState>().goxlr.lock().unwrap() = Some(gtx);

            // Bandeja del sistema.
            let show = MenuItem::with_id(app, "show", "Abrir Mega Mixer", true, None::<&str>)?;
            let reset = MenuItem::with_id(app, "reset", "Restablecer salidas de Windows", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let exit = MenuItem::with_id(app, "quit", "Salir", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &reset, &sep, &exit])?;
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
