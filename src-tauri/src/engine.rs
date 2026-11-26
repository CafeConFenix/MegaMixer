//! Motor: cada medio segundo mira qué programas suenan y aplica el patch bay.
//! Entre medias, unas 15 veces por segundo, lee los medidores para la interfaz.
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mega_core::gain::fader_to_gain;
use mega_core::plan::{plan_source, Parking, Plan, SourceKind, SourceView};

use crate::config::ParkingCfg;
use crate::model::{AppLive, DeviceInfo, Shared, MIC_KEY, OUT_PREFIX};
use crate::win::devices::{self, Endpoint};
use crate::win::policy::PolicyConfig;
use crate::win::sessions::{self, Session};
use crate::win::stream::{Route, Source};
use crate::win::ComGuard;
use crate::SYSTEM_KEY;

pub enum Cmd {
    Refresh,
    SetOutputVolume(String, u16),
    SetOutputMute(String, bool),
    ResetWindowsRouting,
    Shutdown(mpsc::Sender<()>),
}

pub enum Notify {
    State,
    Meters(BTreeMap<String, f32>),
}

pub type Notifier = Arc<dyn Fn(Notify) + Send + Sync>;

const TICK: Duration = Duration::from_millis(66);
const RECONCILE_EVERY: u32 = 8;
const DEVICES_EVERY: Duration = Duration::from_secs(3);
const RETRY_AFTER: Duration = Duration::from_secs(5);

pub fn spawn(shared: Arc<Shared>, notify: Notifier) -> mpsc::Sender<Cmd> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("mega-engine".into())
        .spawn(move || {
            let _com = ComGuard::init();
            let mut eng = match Engine::new(shared, notify) {
                Ok(e) => e,
                Err(e) => {
                    crate::log(&format!("no se pudo iniciar el motor: {e}"));
                    return;
                }
            };
            eng.run(rx);
        })
        .expect("hilo del motor");
    tx
}

#[derive(Clone, PartialEq)]
struct RouteSpec {
    source: Source,
    outputs: Vec<String>,
}

struct LiveRoute {
    spec: RouteSpec,
    route: Route,
}

struct Engine {
    shared: Arc<Shared>,
    notify: Notifier,
    en: windows::Win32::Media::Audio::IMMDeviceEnumerator,
    policy: Option<PolicyConfig>,
    outputs: Vec<DeviceInfo>,
    endpoints: HashMap<String, Endpoint>,
    last_devices: Option<Instant>,
    sessions: Vec<Session>,
    routes: HashMap<String, LiveRoute>,
    retry_at: HashMap<String, Instant>,
    applied_policy: HashMap<u32, Option<String>>,
    applied_volume: HashMap<u32, (u32, bool)>,
}

impl Engine {
    fn new(shared: Arc<Shared>, notify: Notifier) -> windows::core::Result<Engine> {
        let policy = match PolicyConfig::new() {
            Ok(p) => Some(p),
            Err(e) => {
                crate::log(&format!("AudioPolicyConfig no disponible: {e}"));
                None
            }
        };
        Ok(Engine {
            shared,
            notify,
            en: devices::enumerator()?,
            policy,
            outputs: Vec::new(),
            endpoints: HashMap::new(),
            last_devices: None,
            sessions: Vec::new(),
            routes: HashMap::new(),
            retry_at: HashMap::new(),
            applied_policy: HashMap::new(),
            applied_volume: HashMap::new(),
        })
    }

    fn run(&mut self, rx: mpsc::Receiver<Cmd>) {
        let mut tick: u32 = 0;
        loop {
            let mut force = false;
            match rx.recv_timeout(TICK) {
                Ok(Cmd::Refresh) => force = true,
                Ok(Cmd::SetOutputVolume(id, v)) => {
                    if let Some(ep) = self.endpoints.get(&id) {
                        ep.set_volume(v);
                    }
                    force = true;
                }
                Ok(Cmd::SetOutputMute(id, m)) => {
                    if let Some(ep) = self.endpoints.get(&id) {
                        ep.set_mute(m);
                    }
                    force = true;
                }
                Ok(Cmd::ResetWindowsRouting) => {
                    if let Some(p) = &self.policy {
                        let _ = p.clear_all();
                    }
                    self.applied_policy.clear();
                    force = true;
                }
                Ok(Cmd::Shutdown(ack)) => {
                    self.restore();
                    let _ = ack.send(());
                    return;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.restore();
                    return;
                }
            }
            if force || tick % RECONCILE_EVERY == 0 {
                self.reconcile();
                (self.notify)(Notify::State);
            }
            let levels = self.meters();
            (self.notify)(Notify::Meters(levels));
            tick = tick.wrapping_add(1);
        }
    }

    fn refresh_devices(&mut self) -> Vec<DeviceInfo> {
        let due = self.last_devices.map(|t| t.elapsed() >= DEVICES_EVERY).unwrap_or(true);
        let mut inputs = Vec::new();
        if due {
            self.outputs = devices::list_outputs(&self.en).unwrap_or_default();
            inputs = devices::list_inputs(&self.en).unwrap_or_default();
            self.endpoints.retain(|id, _| self.outputs.iter().any(|d| &d.id == id));
            for d in &self.outputs {
                if !self.endpoints.contains_key(&d.id) {
                    if let Ok(dev) = devices::by_id(&self.en, &d.id) {
                        if let Ok(ep) = Endpoint::open(&dev) {
                            self.endpoints.insert(d.id.clone(), ep);
                        }
                    }
                }
            }
            self.last_devices = Some(Instant::now());
        }
        inputs
    }

    fn reconcile(&mut self) {
        let device_scan = self.last_devices.map(|t| t.elapsed() >= DEVICES_EVERY).unwrap_or(true);
        let inputs = self.refresh_devices();
        self.sessions = sessions::list(&self.en, &self.outputs);

        // Agrupa sesiones por programa.
        let mut groups: BTreeMap<String, (String, Vec<usize>)> = BTreeMap::new();
        for (i, s) in self.sessions.iter().enumerate() {
            groups
                .entry(s.key.clone())
                .or_insert_with(|| (s.name.clone(), Vec::new()))
                .1
                .push(i);
        }

        struct Todo {
            key: String,
            plan: Plan,
            idx: Vec<usize>,
        }
        let mut todo: Vec<Todo> = Vec::new();
        let mic_plan;
        let mic_device;
        let mut save = None;
        {
            let mut m = self.shared.model.lock().unwrap();
            m.outputs = self.outputs.clone();
            if device_scan {
                m.inputs = inputs;
            }
            m.out_levels = self.endpoints.iter().map(|(id, ep)| (id.clone(), ep.get())).collect();
            let mut apps: Vec<AppLive> = groups
                .iter()
                .map(|(k, (n, _))| AppLive {
                    key: k.clone(),
                    name: n.clone(),
                })
                .collect();
            apps.sort_by_key(|a| (a.key == SYSTEM_KEY, a.name.to_lowercase()));
            m.apps = apps;

            // Programas nuevos: se conectan a la salida predeterminada (como ya sonaban).
            let default_out = self.outputs.iter().find(|d| d.is_default).map(|d| d.id.clone());
            if let Some(def) = &default_out {
                if m.cfg.visible_outputs.is_empty() {
                    m.cfg.visible_outputs.push(def.clone());
                    m.cfg_dirty = true;
                }
                let keys: Vec<String> = groups.keys().cloned().collect();
                for key in keys {
                    if m.cfg.known_apps.insert(key.clone()) {
                        if !m.patchbay().has_any(&key) {
                            let _ = m.connect(&key, def);
                        }
                        m.cfg_dirty = true;
                    }
                }
            }

            let present = |id: &String| self.outputs.iter().any(|d| &d.id == id);
            let mut warnings = Vec::new();
            let parking = match &m.cfg.parking {
                ParkingCfg::None => Parking::None,
                ParkingCfg::MuteSession => Parking::MuteSession,
                ParkingCfg::Device(id) if present(id) => Parking::Device(id.clone()),
                ParkingCfg::Device(_) => {
                    warnings.push(
                        "El dispositivo de aparcamiento no está conectado: boost y copias en modo limitado.".into(),
                    );
                    Parking::None
                }
            };
            if self.policy.is_none() {
                warnings.push("Esta versión de Windows no permite elegir la salida de cada programa.".into());
            }
            let pb = m.patchbay();
            for (key, (_, idx)) in &groups {
                let view = SourceView {
                    kind: SourceKind::App,
                    gain_pct: m.cfg.volume(key),
                    muted: m.cfg.muted(key),
                    outputs: pb.outputs_of(key).into_iter().filter(present).collect(),
                };
                if view.gain_pct > 100 && parking == Parking::None && key != SYSTEM_KEY {
                    warnings.push(format!(
                        "{}: el boost por encima de 100 % necesita un dispositivo de aparcamiento (Ajustes).",
                        groups[key].0
                    ));
                }
                todo.push(Todo {
                    key: key.clone(),
                    plan: plan_source(&view, &parking, true),
                    idx: idx.clone(),
                });
            }
            let mic_view = SourceView {
                kind: SourceKind::Mic,
                gain_pct: m.cfg.volume(MIC_KEY),
                muted: m.cfg.muted(MIC_KEY),
                outputs: pb.outputs_of(MIC_KEY).into_iter().filter(present).collect(),
            };
            mic_plan = plan_source(&mic_view, &Parking::None, m.cfg.monitor);
            mic_device = m.cfg.mic_device.clone();
            m.warnings = warnings;
            if m.cfg_dirty {
                m.cfg_dirty = false;
                save = Some(m.cfg.clone());
            }
        }
        if let Some(cfg) = save {
            cfg.save();
        }

        // Aplica los planes.
        let mut wanted: HashMap<String, (RouteSpec, f32)> = HashMap::new();
        for t in &todo {
            let system = t.key == SYSTEM_KEY;
            for &i in &t.idx {
                let pid = self.sessions[i].pid;
                match &t.plan {
                    Plan::Silent => self.set_session(i, 0.0, true),
                    Plan::Direct { output, volume } => {
                        if !system {
                            self.set_policy(pid, Some(output));
                        }
                        self.set_session(i, *volume, false);
                    }
                    Plan::Engine { outputs, park, .. } => match park {
                        Parking::Device(id) => {
                            self.set_policy(pid, Some(id));
                            self.set_session(i, 1.0, false);
                        }
                        Parking::MuteSession => {
                            self.set_policy(pid, outputs.first());
                            self.set_session(i, 1.0, true);
                        }
                        Parking::None => self.set_session(i, 1.0, false),
                    },
                    Plan::Hybrid {
                        primary,
                        primary_volume,
                        ..
                    } => {
                        if !system {
                            self.set_policy(pid, Some(primary));
                        }
                        self.set_session(i, *primary_volume, false);
                    }
                }
            }
            if system {
                continue; // los sonidos del sistema no se pueden capturar por proceso
            }
            let Some(&first) = t.idx.first() else { continue };
            let pid = self.sessions[first].pid;
            match &t.plan {
                Plan::Engine { outputs, gain, .. } => {
                    wanted.insert(
                        t.key.clone(),
                        (
                            RouteSpec {
                                source: Source::Process(pid),
                                outputs: outputs.clone(),
                            },
                            *gain,
                        ),
                    );
                }
                Plan::Hybrid { extra, gain, .. } => {
                    wanted.insert(
                        t.key.clone(),
                        (
                            RouteSpec {
                                source: Source::Process(pid),
                                outputs: extra.clone(),
                            },
                            *gain,
                        ),
                    );
                }
                _ => {}
            }
        }
        if let Plan::Engine { outputs, gain, .. } = &mic_plan {
            wanted.insert(
                MIC_KEY.into(),
                (
                    RouteSpec {
                        source: Source::Mic(mic_device),
                        outputs: outputs.clone(),
                    },
                    *gain,
                ),
            );
        }
        self.sync_routes(wanted);

        // Limpia cachés de procesos que ya no existen.
        let alive: Vec<u32> = self.sessions.iter().map(|s| s.pid).collect();
        self.applied_volume.retain(|pid, _| alive.contains(pid));
    }

    fn sync_routes(&mut self, wanted: HashMap<String, (RouteSpec, f32)>) {
        self.routes.retain(|k, _| wanted.contains_key(k));
        for (key, (spec, gain)) in wanted {
            let restart = match self.routes.get(&key) {
                Some(r) => r.spec != spec || r.route.failed(),
                None => true,
            };
            if !restart {
                self.routes[&key].route.set_gain(gain);
                continue;
            }
            if let Some(t) = self.retry_at.get(&key) {
                if Instant::now() < *t {
                    continue;
                }
            }
            let was_failed = self.routes.get(&key).map(|r| r.route.failed()).unwrap_or(false);
            self.routes.remove(&key);
            if was_failed {
                self.retry_at.insert(key.clone(), Instant::now() + RETRY_AFTER);
            } else {
                self.retry_at.remove(&key);
            }
            let route = Route::start(spec.source.clone(), spec.outputs.clone(), gain);
            self.routes.insert(key, LiveRoute { spec, route });
        }
    }

    fn set_policy(&mut self, pid: u32, device: Option<&String>) {
        let Some(p) = &self.policy else { return };
        let want = device.cloned();
        if self.applied_policy.get(&pid) == Some(&want) {
            return;
        }
        match p.set_app_output(pid, want.as_deref()) {
            Ok(()) => {
                self.applied_policy.insert(pid, want);
            }
            Err(e) => crate::log(&format!("salida de pid {pid}: {e}")),
        }
    }

    fn set_session(&mut self, idx: usize, volume: f32, mute: bool) {
        let s = &self.sessions[idx];
        let want = (volume.to_bits(), mute);
        if self.applied_volume.get(&s.pid) == Some(&want) {
            return;
        }
        s.set(volume, mute);
        self.applied_volume.insert(s.pid, want);
    }

    fn meters(&mut self) -> BTreeMap<String, f32> {
        let mut out = BTreeMap::new();
        for s in &self.sessions {
            let p = s.peak();
            let e = out.entry(s.key.clone()).or_insert(0.0f32);
            *e = e.max(p);
        }
        for (key, r) in &self.routes {
            let p = r.route.take_peak();
            let e = out.entry(key.clone()).or_insert(0.0f32);
            *e = e.max(p);
        }
        for (id, ep) in &self.endpoints {
            out.insert(format!("{OUT_PREFIX}{id}"), ep.peak());
        }
        out
    }

    /// Al salir: para las copias y deja cada programa sonando por su cuenta.
    fn restore(&mut self) {
        self.routes.clear();
        let pb_and_cfg = {
            let m = self.shared.model.lock().unwrap();
            (m.patchbay(), m.cfg.clone())
        };
        let (pb, cfg) = pb_and_cfg;
        for i in 0..self.sessions.len() {
            let (pid, key) = (self.sessions[i].pid, self.sessions[i].key.clone());
            let first = pb
                .outputs_of(&key)
                .into_iter()
                .find(|o| self.outputs.iter().any(|d| &d.id == o));
            if key != SYSTEM_KEY {
                self.applied_policy.remove(&pid);
                self.set_policy(pid, first.as_ref());
            }
            self.applied_volume.remove(&pid);
            let vol = fader_to_gain(cfg.volume(&key)).min(1.0);
            self.set_session(i, vol, cfg.muted(&key) || first.is_none());
        }
        cfg.save();
    }
}
