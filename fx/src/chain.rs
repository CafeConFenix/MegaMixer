//! Cadena de plugins: procesa audio estéreo intercalado, en serie, sin reservar memoria.
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use vst3_host::{AudioBuffers, Plugin};

use crate::{BLOCK, CHANNELS, RATE};

/// Errores seguidos de un plugin antes de apartarlo de la cadena.
const MAX_ERRORS: u32 = 40;

/// Estado de un plugin dentro de la cadena, para enseñarlo en la interfaz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotStatus {
    Ready,
    /// El plugin falló al procesar y se ha apartado.
    Failed,
}

/// Contadores de lo que le pasa a un plugin en la cadena (para diagnosticar desde la interfaz).
#[derive(Default)]
pub struct Stats {
    /// Bloques que ha procesado.
    pub processed: AtomicU64,
    /// Bloques en los que se ha dejado pasar el audio sin tocar porque el plugin estaba ocupado.
    pub skipped: AtomicU64,
    /// Bloques procesados cuya salida es distinta de la entrada.
    pub changed: AtomicU64,
    /// Bloques que han dado error.
    pub errors: AtomicU64,
}

/// Un plugin ya cargado, listo para procesar.
pub struct Slot {
    pub stats: Arc<Stats>,
    pub plugin: Arc<Mutex<Plugin>>,
    pub bypass: Arc<AtomicBool>,
    pub failed: Arc<AtomicBool>,
    errors: AtomicU32,
}

impl Slot {
    pub fn new(plugin: Arc<Mutex<Plugin>>, bypass: bool) -> Slot {
        Slot {
            stats: Arc::default(),
            plugin,
            bypass: Arc::new(AtomicBool::new(bypass)),
            failed: Arc::new(AtomicBool::new(false)),
            errors: AtomicU32::new(0),
        }
    }

    /// Como [`Slot::new`] pero con las banderas compartidas con quien gestiona el plugin
    /// (así cambiar el bypass desde fuera se nota sin reconstruir la cadena).
    pub fn shared(
        plugin: Arc<Mutex<Plugin>>,
        bypass: Arc<AtomicBool>,
        failed: Arc<AtomicBool>,
        stats: Arc<Stats>,
    ) -> Slot {
        Slot {
            stats,
            plugin,
            bypass,
            failed,
            errors: AtomicU32::new(0),
        }
    }

    pub fn into_plugin(self) -> Arc<Mutex<Plugin>> {
        self.plugin
    }

    pub fn status(&self) -> SlotStatus {
        if self.failed.load(Ordering::Relaxed) {
            SlotStatus::Failed
        } else {
            SlotStatus::Ready
        }
    }

    fn active(&self) -> bool {
        !self.bypass.load(Ordering::Relaxed) && !self.failed.load(Ordering::Relaxed)
    }
}

/// Memoria de trabajo de quien procesa (una por hilo de audio).
pub struct Scratch {
    bufs: AudioBuffers,
}

impl Default for Scratch {
    fn default() -> Self {
        let mut bufs = AudioBuffers::new(CHANNELS, CHANNELS, BLOCK, RATE);
        for c in bufs.inputs.iter_mut().chain(bufs.outputs.iter_mut()) {
            c.reserve(BLOCK);
        }
        Scratch { bufs }
    }
}

/// Lista de plugins compartida entre quien la edita (el motor) y quien procesa (el hilo de captura).
#[derive(Default)]
pub struct Chain {
    slots: Mutex<Vec<Slot>>,
    /// Plugins que realmente procesan (sin bypass ni fallo): permite saltarse la cadena sin bloquear.
    active: AtomicUsize,
}

impl Chain {
    pub fn new() -> Arc<Chain> {
        Arc::new(Chain::default())
    }

    /// Cambia el contenido de la cadena. Los plugins que ya no estén se descargan al soltarse.
    /// Devuelve la lista anterior: quien llama decide dónde se destruyen esos plugins
    /// (deben soltarse en el hilo del anfitrión, ver `Host::retire`).
    #[must_use]
    pub fn set(&self, slots: Vec<Slot>) -> Vec<Slot> {
        let n = slots.iter().filter(|s| s.active()).count();
        let old = std::mem::replace(&mut *self.slots.lock().unwrap_or_else(|p| p.into_inner()), slots);
        self.active.store(n, Ordering::Relaxed);
        old
    }

    /// Vuelve a contar los plugins activos (tras cambiar un bypass).
    pub fn refresh(&self) {
        let slots = self.slots.lock().unwrap_or_else(|p| p.into_inner());
        self.active
            .store(slots.iter().filter(|s| s.active()).count(), Ordering::Relaxed);
    }

    pub fn is_idle(&self) -> bool {
        self.active.load(Ordering::Relaxed) == 0
    }

    pub fn len(&self) -> usize {
        self.slots.lock().unwrap_or_else(|p| p.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn statuses(&self) -> Vec<SlotStatus> {
        self.slots
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .map(Slot::status)
            .collect()
    }

    /// Procesa `block` (estéreo intercalado) en el sitio. Nunca espera a un candado del plugin:
    /// si la ventana del plugin lo tiene en ese instante, ese plugin deja pasar el bloque tal cual.
    pub fn process(&self, scratch: &mut Scratch, block: &mut [f32]) {
        if self.is_idle() {
            return;
        }
        let Ok(slots) = self.slots.try_lock() else { return };
        let b = &mut scratch.bufs;
        for chunk in block.chunks_mut(BLOCK * CHANNELS) {
            let frames = chunk.len() / CHANNELS;
            if frames == 0 {
                continue;
            }
            for c in 0..CHANNELS {
                b.inputs[c].resize(frames, 0.0);
                b.outputs[c].resize(frames, 0.0);
            }
            for (i, f) in chunk.chunks_exact(CHANNELS).enumerate() {
                b.inputs[0][i] = f[0];
                b.inputs[1][i] = f[1];
            }
            for s in slots.iter().filter(|s| s.active()) {
                let Ok(mut p) = s.plugin.try_lock() else {
                    s.stats.skipped.fetch_add(1, Ordering::Relaxed);
                    continue;
                };
                let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if p.process_audio(b).is_err() {
                        // La primera vez (o tras cambiar el estado) hay que arrancar el procesado.
                        p.start_processing().is_ok() && p.process_audio(b).is_ok()
                    } else {
                        true
                    }
                }))
                .unwrap_or(false);
                if ok && b.outputs[0].len() == frames {
                    s.errors.store(0, Ordering::Relaxed);
                    s.stats.processed.fetch_add(1, Ordering::Relaxed);
                    let differs =
                        (0..CHANNELS).any(|c| b.inputs[c].iter().zip(&b.outputs[c]).any(|(a, o)| (a - o).abs() > 1e-6));
                    if differs {
                        s.stats.changed.fetch_add(1, Ordering::Relaxed);
                    }
                    // La salida pasa a ser la entrada del siguiente plugin.
                    for c in 0..CHANNELS {
                        let (i, o) = (&mut b.inputs[c], &b.outputs[c]);
                        i.copy_from_slice(o);
                    }
                } else {
                    s.stats.errors.fetch_add(1, Ordering::Relaxed);
                    if s.errors.fetch_add(1, Ordering::Relaxed) + 1 >= MAX_ERRORS {
                        s.failed.store(true, Ordering::Relaxed);
                    }
                }
            }
            for (i, f) in chunk.chunks_exact_mut(CHANNELS).enumerate() {
                f[0] = b.inputs[0][i];
                f[1] = b.inputs[1][i];
            }
        }
    }
}
