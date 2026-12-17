//! Hilos de los plugins: cargar, abrir su ventana, guardar su estado.
//!
//! VST3 exige que todo eso pase en un mismo hilo (en Windows, uno con bucle de mensajes) y que
//! el audio se procese en otro. Cada plugin tiene su propio hilo de control: así uno que tarda
//! mucho en cargar (licencias, WaveShell, Ozone...) o se cuelga no bloquea a los demás.
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use vst3_host::{Plugin, PluginWindow, Vst3Host};

use crate::{BLOCK, RATE};

/// Cuánto se espera a que un plugin termine de cargar.
const LOAD_TIMEOUT: Duration = Duration::from_secs(120);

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
    Load(LoadSpec, Sender<Result<Loaded, HostError>>),
    OpenEditor(Sender<Result<(), HostError>>),
    Save(Sender<Option<Vec<u8>>>),
    /// Cierra la ventana y suelta el plugin del hilo.
    Drop,
    /// Plugins que ya nadie usa: se sueltan aquí, en el hilo que los creó (COM y editores lo exigen).
    Retire(Vec<Arc<Mutex<Plugin>>>),
    Shutdown,
}

struct Thread {
    tx: Sender<Cmd>,
    /// Dirección del plugin (cuando ya está cargado), para saber a qué hilo devolverlo.
    plugin: Option<usize>,
}

/// Mango de los hilos de plugins. Se comparte con `Arc<Host>`; al soltarlo se paran todos.
pub struct Host {
    threads: Mutex<HashMap<u64, Thread>>,
}

impl Host {
    pub fn start() -> Host {
        Host {
            threads: Mutex::new(HashMap::new()),
        }
    }

    fn sender(&self, id: u64) -> Option<Sender<Cmd>> {
        self.threads.lock().ok()?.get(&id).map(|t| t.tx.clone())
    }

    /// Carga un plugin con el identificador `id` (lo elige quien llama; sirve para guardarlo y cerrarlo).
    pub fn load(&self, id: u64, spec: LoadSpec) -> Result<Loaded, HostError> {
        let (tx, rx) = mpsc::channel();
        let (rtx, rrx) = mpsc::channel();
        std::thread::Builder::new()
            .name(format!("mega-vst-{id}"))
            .spawn(move || run(rx))
            .map_err(|e| e.to_string())?;
        if tx.send(Cmd::Load(spec, rtx)).is_err() {
            return Err("el hilo del plugin no responde".into());
        }
        if let Ok(mut t) = self.threads.lock() {
            t.insert(
                id,
                Thread {
                    tx: tx.clone(),
                    plugin: None,
                },
            );
        }
        let r = rrx
            .recv_timeout(LOAD_TIMEOUT)
            .map_err(|_| "el plugin tarda demasiado en cargar (se ha colgado o pide una licencia)".to_string())
            .and_then(|r| r);
        match &r {
            Ok(l) => {
                if let Ok(mut t) = self.threads.lock() {
                    if let Some(th) = t.get_mut(&id) {
                        th.plugin = Some(Arc::as_ptr(&l.plugin) as usize);
                    }
                }
            }
            Err(_) => {
                // Si el hilo termina algún día, que se limpie solo; aquí ya no se espera más.
                let _ = tx.send(Cmd::Shutdown);
                if let Ok(mut t) = self.threads.lock() {
                    t.remove(&id);
                }
            }
        }
        r
    }

    pub fn open_editor(&self, id: u64) -> Result<(), HostError> {
        let tx = self.sender(id).ok_or_else(|| "plugin no cargado".to_string())?;
        let (rtx, rrx) = mpsc::channel();
        if tx.send(Cmd::OpenEditor(rtx)).is_err() {
            return Err("el hilo del plugin no responde".into());
        }
        rrx.recv_timeout(Duration::from_secs(20))
            .map_err(|_| "el plugin no abre su ventana".to_string())?
    }

    /// Estado actual del plugin (para guardarlo en la configuración).
    pub fn save_state(&self, id: u64) -> Option<Vec<u8>> {
        let tx = self.sender(id)?;
        let (rtx, rrx) = mpsc::channel();
        tx.send(Cmd::Save(rtx)).ok()?;
        rrx.recv_timeout(Duration::from_secs(5)).ok().flatten()
    }

    /// Descarga el plugin (y cierra su ventana). El hilo sigue vivo hasta recibir los plugins con `retire`.
    pub fn unload(&self, id: u64) {
        if let Some(tx) = self.sender(id) {
            let _ = tx.send(Cmd::Drop);
        }
    }

    /// Entrega plugins ya descargados para que se destruyan en el hilo que los creó. Si no se hiciera,
    /// el último dueño (el motor o el hilo de audio) los destruiría en un hilo equivocado y puede
    /// cerrar el programa.
    pub fn retire(&self, plugins: Vec<Arc<Mutex<Plugin>>>) {
        let Ok(mut threads) = self.threads.lock() else { return };
        for p in plugins {
            let ptr = Arc::as_ptr(&p) as usize;
            let id = threads.iter().find(|(_, t)| t.plugin == Some(ptr)).map(|(id, _)| *id);
            match id.and_then(|id| threads.remove(&id)) {
                Some(t) => {
                    let _ = t.tx.send(Cmd::Retire(vec![p]));
                    let _ = t.tx.send(Cmd::Shutdown);
                }
                // Sin hilo conocido (ya terminó): no hay mejor sitio que este.
                None => std::mem::forget(p),
            }
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Ok(t) = self.threads.lock() {
            for th in t.values() {
                let _ = th.tx.send(Cmd::Shutdown);
            }
        }
    }
}

struct Entry {
    plugin: Arc<Mutex<Plugin>>,
    window: Option<PluginWindow>,
}

/// Cuerpo del hilo de un plugin: carga uno y atiende su ventana hasta que se descarga.
fn run(rx: Receiver<Cmd>) {
    let _com = ComScope::new();
    let mut host = match Vst3Host::builder().sample_rate(RATE).block_size(BLOCK).build() {
        Ok(h) => h,
        Err(e) => {
            log::error!("vst3: no se pudo iniciar el anfitrión: {e}");
            while let Ok(c) = rx.recv() {
                match c {
                    Cmd::Load(_, r) => {
                        let _ = r.send(Err(format!("no se pudo iniciar VST3: {e}")));
                    }
                    Cmd::OpenEditor(r) => {
                        let _ = r.send(Err("sin plugins".into()));
                    }
                    Cmd::Save(r) => {
                        let _ = r.send(None);
                    }
                    Cmd::Drop | Cmd::Retire(_) => {}
                    Cmd::Shutdown => park_forever(),
                }
            }
            park_forever();
        }
    };
    let mut entry: Option<Entry> = None;
    loop {
        let any_window = entry.as_ref().is_some_and(|e| e.window.is_some());
        // Sin ventana abierta el hilo duerme del todo; con ella, atiende sus eventos ~60 veces por segundo.
        let cmd = if any_window {
            match rx.recv_timeout(Duration::from_millis(16)) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => park_forever(),
            }
        } else {
            match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => park_forever(),
            }
        };
        if let Some(cmd) = cmd {
            match cmd {
                Cmd::Shutdown => {
                    if let Some(mut e) = entry.take() {
                        if let Some(w) = e.window.as_mut() {
                            w.close();
                        }
                        std::mem::forget(e);
                    }
                    park_forever();
                }
                Cmd::Load(spec, reply) => {
                    let r = load(&mut host, &spec);
                    if let Ok(l) = &r {
                        entry = Some(Entry {
                            plugin: l.plugin.clone(),
                            window: None,
                        });
                    }
                    let _ = reply.send(r);
                }
                Cmd::OpenEditor(reply) => {
                    let r = match entry.as_mut() {
                        None => Err("plugin no cargado".to_string()),
                        Some(e) => open_window(e),
                    };
                    let _ = reply.send(r);
                }
                Cmd::Save(reply) => {
                    let state = entry
                        .as_ref()
                        .and_then(|e| e.plugin.lock().ok().and_then(|p| p.save_state().ok()));
                    let _ = reply.send(state);
                }
                // Destruir un plugin de terceros (terminate, FreeLibrary, su ventana) cuelga o cierra
                // el programa en muchos casos (Waves, etc.): se deja aparcado, parado y sin ventana.
                Cmd::Retire(list) => std::mem::forget(list),
                Cmd::Drop => {
                    if let Some(mut e) = entry.take() {
                        if let Some(w) = e.window.as_mut() {
                            w.close();
                        }
                        std::mem::forget(e);
                    }
                }
            }
        }
        pump();
        let closed = match entry.as_ref().and_then(|e| e.window.as_ref()) {
            Some(w) => {
                let _ = w.service_platform_events();
                w.closed_by_user() || !w.is_open()
            }
            None => false,
        };
        if closed {
            if let Some(mut w) = entry.as_mut().and_then(|e| e.window.take()) {
                w.close();
                std::mem::forget(w);
            }
        }
    }
}

/// El hilo no termina nunca: salir descargaría el módulo del plugin y cerraría COM con sus objetos
/// todavía vivos, que es justo lo que cuelga a algunos plugins. El proceso lo limpia todo al salir.
fn park_forever() -> ! {
    loop {
        std::thread::park();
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
