//! Plugins VST3: qué cadenas hay que tener cargadas y cuáles están listas.
//!
//! La configuración (`cfg.fx`) manda: este gestor carga en segundo plano los plugins que faltan,
//! descarga los que sobran y mantiene cada cadena (`mega_fx::Chain`) al día. Las cadenas viven
//! siempre; los hilos de captura solo guardan una referencia.
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mega_core::png::{base64, base64_decode};
use mega_fx::{Chain, Host, LoadSpec, Loaded, Slot};

use crate::config::{link_key, Config};
use crate::model::{FxLive, Model};

/// Cada cuánto se guarda el estado de los plugins cuyo editor se ha abierto.
const COLLECT_EVERY: Duration = Duration::from_secs(8);
/// Al arrancar el programa se espera un poco antes de cargar plugins: con Windows recién iniciado
/// los servicios de licencias (Waves, iZotope...) aún no responden.
const LOAD_DELAY: Duration = Duration::from_secs(8);

/// Espera antes de reintentar un plugin que no pudo cargarse: 20 s, 40 s, 80 s y luego cada 2 min.
fn retry_delay(tries: u32) -> Duration {
    Duration::from_secs((10u64 << tries.clamp(1, 4)).min(120))
}

enum Msg {
    Loaded(u64, Result<Loaded, String>),
    State(u64, Vec<u8>),
    /// El hilo que recoge estados ha terminado.
    CollectDone,
}

struct Live {
    plugin: Arc<Mutex<mega_fx::Plugin>>,
    bypass: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
    name: String,
    has_editor: bool,
    stats: Arc<mega_fx::Stats>,
    /// Contadores (procesados, ocupados, cambiados) en la revisión anterior.
    last: (u64, u64, u64),
}

/// Lo que hay en una cadena ahora mismo: para no reconstruirla si nada ha cambiado.
type Signature = Vec<(u64, bool)>;

pub struct FxManager {
    host: Arc<Host>,
    chains: HashMap<String, Arc<Chain>>,
    live: HashMap<u64, Live>,
    pending: HashSet<u64>,
    /// Plugins que no se pudieron cargar (no se reintenta solo; se quitan y se vuelven a añadir).
    broken: HashMap<u64, (String, Instant)>,
    /// Intentos de carga fallidos por plugin (para espaciar los reintentos).
    tries: HashMap<u64, u32>,
    started: Instant,
    /// Cuándo terminó la última carga (para dejar respirar entre una y otra).
    last_done: Instant,
    applied: HashMap<String, Signature>,
    /// Plugins cuyo editor se ha abierto alguna vez: su estado puede haber cambiado.
    dirty: HashSet<u64>,
    collecting: bool,
    last_collect: Instant,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl FxManager {
    pub fn new(host: Arc<Host>) -> FxManager {
        let (tx, rx) = mpsc::channel();
        FxManager {
            host,
            chains: HashMap::new(),
            live: HashMap::new(),
            pending: HashSet::new(),
            broken: HashMap::new(),
            tries: HashMap::new(),
            started: Instant::now(),
            last_done: Instant::now(),
            applied: HashMap::new(),
            dirty: HashSet::new(),
            collecting: false,
            last_collect: Instant::now(),
            tx,
            rx,
        }
    }

    /// La cadena de `target` (fuente o cable); se crea vacía si no existía.
    pub fn chain(&mut self, target: &str) -> Arc<Chain> {
        self.chains.entry(target.to_string()).or_insert_with(Chain::new).clone()
    }

    pub fn cable_chain(&mut self, source: &str, output: &str) -> Arc<Chain> {
        self.chain(&link_key(source, output))
    }

    /// Cadenas de fuentes y de cables que existen de verdad (un cable quitado deja su cadena dormida).
    fn wanted(cfg: &Config) -> Vec<(&String, &Vec<crate::config::FxSlotCfg>)> {
        cfg.fx
            .iter()
            .filter(|(t, _)| match t.split_once('\u{1f}') {
                None => true,
                Some((s, o)) => cfg.links.iter().any(|(ls, lo)| ls == s && lo == o),
            })
            .collect()
    }

    /// Pone al día cargas, descargas y cadenas según la configuración. No espera a nada.
    pub fn sync(&mut self, m: &mut Model) {
        // Resultados que han llegado de los hilos de carga.
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Loaded(uid, r) => {
                    self.pending.remove(&uid);
                    self.last_done = Instant::now();
                    match r {
                        Ok(l) => {
                            self.live.insert(
                                uid,
                                Live {
                                    plugin: l.plugin,
                                    bypass: Arc::new(AtomicBool::new(false)),
                                    failed: Arc::new(AtomicBool::new(false)),
                                    name: l.name,
                                    has_editor: l.has_editor,
                                    stats: Arc::default(),
                                    last: (0, 0, 0),
                                },
                            );
                        }
                        Err(e) => {
                            crate::log(&format!("plugin {uid}: {e}"));
                            *self.tries.entry(uid).or_insert(0) += 1;
                            self.broken.insert(uid, (e, Instant::now()));
                        }
                    }
                }
                Msg::CollectDone => self.collecting = false,
                Msg::State(uid, bytes) => {
                    if let Some(slot) = m.cfg.fx_slot_mut(uid) {
                        let b64 = base64(&bytes);
                        if slot.state != b64 {
                            slot.state = b64;
                            m.cfg_dirty = true;
                        }
                    }
                }
            }
        }

        // Sin plugins configurados ni cargados no hay nada que revisar.
        if m.cfg.fx.is_empty()
            && self.live.is_empty()
            && self.pending.is_empty()
            && self.broken.is_empty()
            && self.applied.values().all(|s| s.is_empty())
        {
            return;
        }

        // Los plugins que fallaron al cargar se reintentan solos.
        let due: Vec<u64> = self
            .broken
            .iter()
            .filter(|(u, (_, at))| at.elapsed() >= retry_delay(self.tries.get(u).copied().unwrap_or(1)))
            .map(|(u, _)| *u)
            .collect();
        for u in due {
            self.broken.remove(&u);
        }

        let wanted = Self::wanted(&m.cfg);
        let wanted_uids: HashSet<u64> = wanted.iter().flat_map(|(_, c)| c.iter().map(|s| s.uid)).collect();

        // Descarga lo que ya no hace falta.
        let gone: Vec<u64> = self
            .live
            .keys()
            .chain(self.broken.keys())
            .chain(self.pending.iter())
            .filter(|u| !wanted_uids.contains(u))
            .copied()
            .collect();
        let mut retired: Vec<Arc<Mutex<mega_fx::Plugin>>> = Vec::new();
        for uid in gone {
            if let Some(l) = self.live.remove(&uid) {
                self.host.unload(uid);
                retired.push(l.plugin);
            }
            self.broken.remove(&uid);
            self.tries.remove(&uid);
            self.dirty.remove(&uid);
            m.fx_live.remove(&uid);
        }

        // Carga lo que falta, cada plugin en su propio hilo: cargar uno puede tardar segundos.
        // Uno a uno: cargar varios a la vez (sobre todo plugins del mismo WaveShell) puede cerrar el programa.
        'load: for (_, chain) in &wanted {
            for s in chain.iter() {
                if !self.pending.is_empty() || self.last_done.elapsed() < Duration::from_millis(1500) {
                    break 'load;
                }
                if s.bypass
                    || m.fx_hold.contains(&s.uid)
                    || self.started.elapsed() < LOAD_DELAY
                    || self.live.contains_key(&s.uid)
                    || self.pending.contains(&s.uid)
                    || self.broken.contains_key(&s.uid)
                {
                    continue;
                }
                self.pending.insert(s.uid);
                let (host, tx, uid) = (self.host.clone(), self.tx.clone(), s.uid);
                let spec = LoadSpec {
                    path: s.path.clone(),
                    class_id: s.class_id.clone(),
                    state: base64_decode(&s.state).unwrap_or_default(),
                };
                std::thread::spawn(move || {
                    let _ = tx.send(Msg::Loaded(uid, host.load(uid, spec)));
                });
            }
        }

        // Estado visible y banderas de bypass.
        let mut sigs: Vec<(String, Signature, Vec<Slot>)> = Vec::new();
        for (target, chain) in &wanted {
            let mut sig = Signature::new();
            let mut slots = Vec::new();
            for s in chain.iter() {
                let off = s.bypass || m.fx_hold.contains(&s.uid);
                let status = if let Some((e, _)) = self.broken.get(&s.uid) {
                    FxLive {
                        status: "error",
                        has_editor: false,
                        error: Some(format!("{e} (se reintenta solo)")),
                        audio: "none",
                    }
                } else if let Some(l) = self.live.get_mut(&s.uid) {
                    l.bypass.store(off, Ordering::Relaxed);
                    sig.push((s.uid, off));
                    slots.push(Slot::shared(
                        l.plugin.clone(),
                        l.bypass.clone(),
                        l.failed.clone(),
                        l.stats.clone(),
                    ));
                    let now = (
                        l.stats.processed.load(Ordering::Relaxed),
                        l.stats.skipped.load(Ordering::Relaxed),
                        l.stats.changed.load(Ordering::Relaxed),
                    );
                    let before = std::mem::replace(&mut l.last, now);
                    let audio = if off {
                        "none"
                    } else if now.2 > before.2 {
                        "changed"
                    } else if now.0 > before.0 {
                        "same"
                    } else if now.1 > before.1 {
                        "busy"
                    } else {
                        "none"
                    };
                    FxLive {
                        audio,
                        status: if l.failed.load(Ordering::Relaxed) {
                            "failed"
                        } else {
                            "ready"
                        },
                        has_editor: l.has_editor,
                        error: None,
                    }
                } else if off && !self.pending.contains(&s.uid) {
                    FxLive {
                        status: "off",
                        has_editor: false,
                        error: None,
                        audio: "none",
                    }
                } else {
                    FxLive {
                        status: "loading",
                        has_editor: false,
                        error: None,
                        audio: "none",
                    }
                };
                if m.fx_live.get(&s.uid) != Some(&status) {
                    m.fx_live.insert(s.uid, status);
                }
            }
            sigs.push(((*target).clone(), sig, slots));
        }
        for (target, sig, slots) in sigs {
            let chain = self.chain(&target);
            if self.applied.get(&target) != Some(&sig) {
                // Los Slot viejos solo son copias de la referencia: los plugins que siguen vivos no se tocan.
                drop(chain.set(slots));
                self.applied.insert(target, sig);
            } else {
                chain.refresh();
            }
        }
        // Cadenas de cables o fuentes que ya no existen: se vacían.
        let live_targets: HashSet<&String> = wanted.iter().map(|(t, _)| *t).collect();
        let stale: Vec<String> = self
            .applied
            .keys()
            .filter(|t| !live_targets.contains(t) && self.applied.get(*t).is_some_and(|s| !s.is_empty()))
            .cloned()
            .collect();
        for t in stale {
            drop(self.chain(&t).set(Vec::new()));
            self.applied.insert(t, Vec::new());
        }

        // Los plugins descargados se destruyen en el hilo de plugins, nunca aquí.
        self.host.retire(retired);

        // Guarda el estado de los plugins que se han tocado.
        for uid in std::mem::take(&mut m.fx_opened) {
            if self.live.contains_key(&uid) {
                self.dirty.insert(uid);
            }
        }
        if !self.dirty.is_empty() && !self.collecting && self.last_collect.elapsed() >= COLLECT_EVERY {
            self.last_collect = Instant::now();
            self.collecting = true;
            let (host, tx) = (self.host.clone(), self.tx.clone());
            let uids: Vec<u64> = self.dirty.iter().copied().collect();
            std::thread::spawn(move || {
                for uid in uids {
                    if let Some(s) = host.save_state(uid) {
                        let _ = tx.send(Msg::State(uid, s));
                    }
                }
                let _ = tx.send(Msg::CollectDone);
            });
        }
    }

    /// Al cerrar: guarda ahora el estado de los plugins tocados (espera a que contesten).
    pub fn collect_now(&mut self, cfg: &mut Config) {
        for uid in self.dirty.clone() {
            if let Some(bytes) = self.host.save_state(uid) {
                if let Some(slot) = cfg.fx_slot_mut(uid) {
                    slot.state = base64(&bytes);
                }
            }
        }
    }
}
