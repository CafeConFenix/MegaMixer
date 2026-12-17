//! Hilo de control de los plugins: cargar, abrir su ventana, guardar su estado.
//!
//! VST3 exige que todo eso pase en un mismo hilo (en Windows, uno con bucle de mensajes) y que
//! el audio se procese en otro. Aquí vive el primero; el segundo es el hilo de captura de cada ruta.
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use vst3_host::{Plugin, PluginWindow, Vst3Host};

use crate::{BLOCK, RATE};

/// Qué cargar. `state` vacío = ajustes por defecto del plugin.
#[derive(Debug, Clone, Default)]
pub struct LoadSpec {
    pub path: String,
    pub class_id: String,
    pub state: Vec<u8>,
}

pub struct Loaded {
    pub plugin: Arc<Mutex<Plugin>>,
    pub name: String,
    pub has_editor: bool,
}

pub type HostError = String;

enum Cmd {
    Load(u64, LoadSpec, Sender<Result<Loaded, HostError>>),
    OpenEditor(u64, Sender<Result<(), HostError>>),
    Save(u64, Sender<Option<Vec<u8>>>),
    Drop(u64),
    /// Plugins que ya nadie usa: se sueltan aquí, en el hilo que los creó (COM y editores lo exigen).
    Retire(Vec<Arc<Mutex<Plugin>>>),
    Shutdown,
}

/// Mango del hilo de control. Barato de clonar la referencia (`Arc<Host>`); al soltarlo se para.
pub struct Host {
    tx: Mutex<Sender<Cmd>>,
}

impl Host {
    pub fn start() -> Host {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("mega-vst".into())
            .spawn(move || run(rx))
            .expect("hilo vst");
        Host { tx: Mutex::new(tx) }
    }

    fn send(&self, c: Cmd) -> bool {
        self.tx.lock().map(|t| t.send(c).is_ok()).unwrap_or(false)
    }

    /// Carga un plugin con el identificador `id` (lo elige quien llama; sirve para guardarlo y cerrarlo).
    pub fn load(&self, id: u64, spec: LoadSpec) -> Result<Loaded, HostError> {
        let (tx, rx) = mpsc::channel();
        if !self.send(Cmd::Load(id, spec, tx)) {
            return Err("el hilo de plugins no responde".into());
        }
        rx.recv_timeout(Duration::from_secs(30))
            .map_err(|_| "el plugin tarda demasiado en cargar".to_string())?
    }

    pub fn open_editor(&self, id: u64) -> Result<(), HostError> {
        let (tx, rx) = mpsc::channel();
        if !self.send(Cmd::OpenEditor(id, tx)) {
            return Err("el hilo de plugins no responde".into());
        }
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|_| "el plugin no abre su ventana".to_string())?
    }

    /// Estado actual del plugin (para guardarlo en la configuración).
    pub fn save_state(&self, id: u64) -> Option<Vec<u8>> {
        let (tx, rx) = mpsc::channel();
        if !self.send(Cmd::Save(id, tx)) {
            return None;
        }
        rx.recv_timeout(Duration::from_secs(5)).ok().flatten()
    }

    /// Descarga el plugin (y cierra su ventana).
    pub fn unload(&self, id: u64) {
        self.send(Cmd::Drop(id));
    }

    /// Entrega plugins ya descargados para que se destruyan en el hilo de plugins. Si no se hiciera,
    /// el último dueño (el motor o el hilo de audio) los destruiría en un hilo equivocado y puede
    /// cerrar el programa.
    pub fn retire(&self, plugins: Vec<Arc<Mutex<Plugin>>>) {
        if !plugins.is_empty() {
            self.send(Cmd::Retire(plugins));
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.send(Cmd::Shutdown);
    }
}

struct Entry {
    plugin: Arc<Mutex<Plugin>>,
    window: Option<PluginWindow>,
}

fn run(rx: Receiver<Cmd>) {
    let _com = ComScope::new();
    let mut host = match Vst3Host::builder().sample_rate(RATE).block_size(BLOCK).build() {
        Ok(h) => h,
        Err(e) => {
            log::error!("vst3: no se pudo iniciar el anfitrión: {e}");
            // Sigue vivo para contestar con el error en vez de colgar a quien pregunte.
            while let Ok(c) = rx.recv() {
                match c {
                    Cmd::Load(_, _, r) => {
                        let _ = r.send(Err(format!("no se pudo iniciar VST3: {e}")));
                    }
                    Cmd::OpenEditor(_, r) => {
                        let _ = r.send(Err("sin plugins".into()));
                    }
                    Cmd::Save(_, r) => {
                        let _ = r.send(None);
                    }
                    Cmd::Drop(_) | Cmd::Retire(_) => {}
                    Cmd::Shutdown => return,
                }
            }
            return;
        }
    };
    let mut entries: HashMap<u64, Entry> = HashMap::new();
    loop {
        let any_window = entries.values().any(|e| e.window.is_some());
        // Sin ventanas abiertas el hilo duerme del todo; con alguna, atiende sus eventos ~60 veces por segundo.
        let cmd = if any_window {
            match rx.recv_timeout(Duration::from_millis(16)) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => return,
            }
        };
        if let Some(cmd) = cmd {
            match cmd {
                Cmd::Shutdown => return,
                Cmd::Load(id, spec, reply) => {
                    let r = load(&mut host, &spec);
                    if let Ok(l) = &r {
                        entries.insert(
                            id,
                            Entry {
                                plugin: l.plugin.clone(),
                                window: None,
                            },
                        );
                    }
                    let _ = reply.send(r);
                }
                Cmd::OpenEditor(id, reply) => {
                    let r = match entries.get_mut(&id) {
                        None => Err("plugin no cargado".to_string()),
                        Some(e) => open_window(e),
                    };
                    let _ = reply.send(r);
                }
                Cmd::Save(id, reply) => {
                    let state = entries
                        .get(&id)
                        .and_then(|e| e.plugin.lock().ok().and_then(|p| p.save_state().ok()));
                    let _ = reply.send(state);
                }
                Cmd::Retire(list) => {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || drop(list)));
                }
                Cmd::Drop(id) => {
                    if let Some(mut e) = entries.remove(&id) {
                        if let Some(w) = e.window.as_mut() {
                            w.close();
                        }
                    }
                }
            }
        }
        pump();
        for e in entries.values_mut() {
            let closed = match e.window.as_ref() {
                Some(w) => {
                    let _ = w.service_platform_events();
                    w.closed_by_user() || !w.is_open()
                }
                None => false,
            };
            if closed {
                if let Some(mut w) = e.window.take() {
                    w.close();
                }
            }
        }
    }
}

fn load(host: &mut Vst3Host, spec: &LoadSpec) -> Result<Loaded, HostError> {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut plugin = if spec.class_id.is_empty() {
            host.load_plugin(&spec.path)
        } else {
            host.load_plugin_class(&spec.path, &spec.class_id)
        }
        .map_err(|e| e.to_string())?;
        if !spec.state.is_empty() {
            if let Err(e) = plugin.load_state(&spec.state) {
                log::warn!("vst3: no se pudo restaurar el estado de {}: {e}", plugin.info().name);
            }
        }
        plugin.start_processing().map_err(|e| e.to_string())?;
        let name = plugin.info().name.clone();
        let has_editor = plugin.has_editor();
        Ok(Loaded {
            plugin: Arc::new(Mutex::new(plugin)),
            name,
            has_editor,
        })
    }));
    r.unwrap_or_else(|_| Err("el plugin se ha cerrado de golpe al cargar".to_string()))
}

fn open_window(e: &mut Entry) -> Result<(), HostError> {
    if let Some(w) = e.window.as_ref() {
        if w.is_open() {
            return Ok(()); // ya está abierta
        }
    }
    let mut w = PluginWindow::new(e.plugin.clone());
    w.open().map_err(|err| err.to_string())?;
    e.window = Some(w);
    Ok(())
}

/// Atiende los mensajes de las ventanas de plugin (solo hace falta en Windows).
#[cfg(windows)]
fn pump() {
    use winapi::um::winuser::{DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE};
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(not(windows))]
fn pump() {}

/// Los editores de muchos plugins (JUCE y otros) necesitan COM en modo apartamento en su hilo.
#[cfg_attr(not(windows), allow(dead_code))]
struct ComScope(bool);

impl ComScope {
    #[cfg(windows)]
    fn new() -> ComScope {
        use winapi::um::combaseapi::CoInitializeEx;
        use winapi::um::objbase::COINIT_APARTMENTTHREADED;
        ComScope(unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED) } >= 0)
    }
    #[cfg(not(windows))]
    fn new() -> ComScope {
        ComScope(false)
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.0 {
            unsafe { winapi::um::combaseapi::CoUninitialize() };
        }
    }
}
