//! Motor: cada medio segundo mira qué programas suenan y aplica el patch bay.
//! Entre medias, unas 15 veces por segundo, lee los medidores para la interfaz.
//!
//! Está pensado para cualquier PC: sin tarjeta de sonido, sin micrófono, con el servicio de
//! audio de Windows parado o con dispositivos que se conectan y desconectan en cualquier momento.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mega_core::gain::fader_to_gain;
use mega_core::plan::{plan_source, Parking, Plan, SourceKind, SourceView};

use crate::config::{link_key, Config, ParkingCfg};
use crate::fx::FxManager;
use crate::model::{AppLive, DeviceInfo, Shared, Warning, MIC_KEY, OUT_PREFIX};
use crate::win::devices::{self, Endpoint};
use crate::win::policy::PolicyConfig;
use crate::win::sessions::{self, Session, SessionCache};
use crate::win::stream::{MicFx, Route, RouteFx, Source};
use crate::win::{icons, ComGuard};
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

/// Con la ventana a la vista: medidores a ~15 por segundo.
const TICK: Duration = Duration::from_millis(66);
/// Con la ventana escondida: solo se revisan programas y dispositivos.
const HIDDEN_TICK: Duration = Duration::from_millis(500);
const RECONCILE_EVERY: u32 = 8;
const DEVICES_EVERY: Duration = Duration::from_secs(3);
const RETRY_AFTER: Duration = Duration::from_secs(5);
const AUDIO_SERVICE_RETRY: Duration = Duration::from_secs(3);

/// Nombres de dispositivos virtuales que sirven como aparcamiento.
const PARKING_HINTS: [&str; 4] = ["cable input", "vb-audio", "voicemeeter input", "virtual audio cable"];

pub fn spawn(shared: Arc<Shared>, notify: Notifier) -> mpsc::Sender<Cmd> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("mega-engine".into())
        .spawn(move || {
            let _com = ComGuard::init();
            // Si el servicio de audio de Windows no responde, se reintenta sin cerrar el programa.
            let mut eng = loop {
                match Engine::new(shared.clone(), notify.clone()) {
                    Ok(e) => break e,
                    Err(e) => {
                        crate::log(&format!("servicio de audio no disponible: {e}"));
                        shared.model.lock().unwrap_or_else(|p| p.into_inner()).warnings =
                            vec![Warning::new("audio_service")];
                        notify(Notify::State);
                        match rx.recv_timeout(AUDIO_SERVICE_RETRY) {
                            Ok(Cmd::Shutdown(ack)) => {
                                let _ = ack.send(());
                                return;
                            }
                            Err(RecvTimeoutError::Disconnected) => return,
                            _ => {}
                        }
                    }
                }
            };
            // Un fallo inesperado en una pasada no debe dejar el enrutado muerto ni cerrar el programa.
            loop {
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| eng.run(&rx)));
                match r {
                    Ok(()) => break,
                    Err(_) => {
                        crate::log("el motor de audio ha fallado; se reinicia");
                        std::thread::sleep(Duration::from_secs(1));
                    }
                }
            }
        })
        .expect("hilo del motor");
    tx
}

#[derive(Clone, PartialEq)]
struct RouteSpec {
    source: Source,
    outputs: Vec<String>,
}

/// ¿Hay algún plugin activo en la fuente o en alguno de sus cables?
fn has_fx(cfg: &Config, key: &str, outputs: &[String]) -> bool {
    cfg.fx_active(key) || outputs.iter().any(|o| cfg.fx_active(&link_key(key, o)))
}

struct LiveRoute {
    spec: RouteSpec,
    route: Route,
}

/// Qué hacer con cada programa en esta pasada.
enum Action {
    Plan(Plan),
    /// Sus salidas están desconectadas: que suene por la predeterminada de Windows.
    Fallback(f32),
}

struct Todo {
    key: String,
    action: Action,
    idx: Vec<usize>,
    /// Ganancia de cada cable de salida, en el mismo orden que las salidas presentes del plan.
    levels: Vec<f32>,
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
    session_cache: SessionCache,
    routes: HashMap<String, LiveRoute>,
    retry_at: HashMap<String, Instant>,
    /// Rutas que fallaron (se avisa en pantalla con el nombre del programa).
    failed: BTreeSet<String>,
    names: HashMap<String, String>,
    applied_policy: HashMap<u32, Option<String>>,
    /// Última vez que se comprobó en Windows la salida de cada programa.
    policy_checked: HashMap<u32, Instant>,
    lost_logs: u32,
    last_routing: Vec<String>,
    last_routing_log: Instant,
    /// Programas a los que Windows rechazó la salida: no se insiste hasta pasado un rato.
    policy_failed: HashMap<u32, Instant>,
    /// Iconos ya buscados (también los que no se encontraron, para no repetir).
    icons: HashMap<String, Option<String>>,
    /// Plugins VST3; no existe hasta que hay algún efecto configurado.
    fx: Option<FxManager>,
}

impl Engine {
    fn new(shared: Arc<Shared>, notify: Notifier) -> windows::core::Result<Engine> {
        let en = devices::enumerator()?;
        let policy = match PolicyConfig::new() {
            Ok(p) => Some(p),
            Err(e) => {
                crate::log(&format!("AudioPolicyConfig no disponible: {e}"));
                None
            }
        };
        let fx = FxManager::new(shared.fx_host());
        Ok(Engine {
            shared,
            notify,
            en,
            policy,
            outputs: Vec::new(),
            endpoints: HashMap::new(),
            last_devices: None,
            sessions: Vec::new(),
            session_cache: SessionCache::default(),
            routes: HashMap::new(),
            retry_at: HashMap::new(),
            failed: BTreeSet::new(),
            names: HashMap::new(),
            applied_policy: HashMap::new(),
            policy_checked: HashMap::new(),
            lost_logs: 0,
            last_routing: Vec::new(),
            last_routing_log: Instant::now(),
            policy_failed: HashMap::new(),
            icons: HashMap::new(),
            fx: Some(fx),
        })
    }

    fn run(&mut self, rx: &mpsc::Receiver<Cmd>) {
        let mut tick: u32 = 0;
        let mut last_steps: Vec<(String, u32)> = Vec::new();
        loop {
            let mut force = false;
            let visible = self.shared.ui_visible.load(Ordering::Relaxed);
            let first = match rx.recv_timeout(if visible { TICK } else { HIDDEN_TICK }) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => {
                    self.restore();
                    return;
                }
            };
            // Junta todas las órdenes pendientes (un fader MIDI manda decenas por segundo).
            let mut cmds: Vec<Cmd> = first.into_iter().collect();
            cmds.extend(rx.try_iter());
            for cmd in cmds {
                match cmd {
                    Cmd::Refresh => force = true,
                    Cmd::SetOutputVolume(id, v) => {
                        if let Some(ep) = self.endpoints.get(&id) {
                            ep.set_volume(v);
                        }
                        force = true;
                    }
                    Cmd::SetOutputMute(id, m) => {
                        if let Some(ep) = self.endpoints.get(&id) {
                            ep.set_mute(m);
                        }
                        force = true;
                    }
                    Cmd::ResetWindowsRouting => {
                        if let Some(p) = &self.policy {
                            let _ = p.clear_all();
                        }
                        self.applied_policy.clear();
                        force = true;
                    }
                    Cmd::Shutdown(ack) => {
                        self.collect_fx();
                        self.restore();
                        let _ = ack.send(());
                        return;
                    }
                }
            }
            // Escondida, cada vuelta ya dura medio segundo: se revisa en todas.
            let visible = self.shared.ui_visible.load(Ordering::Relaxed);
            if force || !visible || tick % RECONCILE_EVERY == 0 {
                self.reconcile();
                (self.notify)(Notify::State);
            }
            if visible {
                let levels = self.meters();
                // La interfaz dibuja 18 escalones: si ninguno cambia, no se le manda nada.
                let steps: Vec<(String, u32)> = levels
                    .iter()
                    .map(|(k, v)| (k.clone(), (v.clamp(0.0, 1.0) * 18.0).round() as u32))
                    .collect();
                if steps != last_steps {
                    last_steps = steps;
                    (self.notify)(Notify::Meters(levels));
                }
            } else {
                last_steps.clear();
            }
            tick = tick.wrapping_add(1);
        }
    }

    /// Relee dispositivos cada pocos segundos. Devuelve los micrófonos si ha releído.
    fn refresh_devices(&mut self) -> Option<Vec<DeviceInfo>> {
        let due = self.last_devices.map(|t| t.elapsed() >= DEVICES_EVERY).unwrap_or(true);
        if !due {
            return None;
        }
        self.outputs = devices::list_outputs(&self.en).unwrap_or_default();
        let inputs = devices::list_inputs(&self.en).unwrap_or_default();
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
        Some(inputs)
    }

    fn reconcile(&mut self) {
        let inputs = self.refresh_devices();
        self.sessions = sessions::list(&self.en, &self.outputs, &mut self.session_cache);
        let live: HashSet<u32> = self.sessions.iter().map(|s| s.pid).collect();
        self.applied_policy.retain(|pid, _| live.contains(pid));
        self.policy_checked.retain(|pid, _| live.contains(pid));
        self.policy_failed.retain(|pid, _| live.contains(pid));

        // Agrupa sesiones por programa.
        let mut groups: BTreeMap<String, (String, Vec<usize>)> = BTreeMap::new();
        for (i, s) in self.sessions.iter().enumerate() {
            groups
                .entry(s.key.clone())
                .or_insert_with(|| (s.name.clone(), Vec::new()))
                .1
                .push(i);
        }
        for (k, (n, _)) in &groups {
            self.names.insert(k.clone(), n.clone());
        }
        // Iconos de los programas nuevos (una vez por programa).
        let mut new_icons = Vec::new();
        for (k, (_, idx)) in &groups {
            if k == SYSTEM_KEY || self.icons.contains_key(k) {
                continue;
            }
            let icon = idx.iter().find_map(|&i| icons::for_process(self.sessions[i].pid));
            if let Some(icon) = &icon {
                new_icons.push((k.clone(), icon.clone()));
            }
            self.icons.insert(k.clone(), icon);
        }

        let mut todo: Vec<Todo> = Vec::new();
        let mic_plan;
        let mic_levels: Vec<f32>;
        let mic_device;
        let mic_fx;
        let mut save = None;
        {
            let mut m = self.shared.model.lock().unwrap_or_else(|p| p.into_inner());
            m.outputs = self.outputs.clone();
            m.icons.extend(new_icons);
            if let Some(inputs) = inputs {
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

            // Recuerda el nombre de cada salida para mostrarlo aunque se desconecte.
            for d in &self.outputs {
                if m.cfg.output_names.get(&d.id) != Some(&d.name) {
                    m.cfg.output_names.insert(d.id.clone(), d.name.clone());
                    m.cfg_dirty = true;
                }
            }

            // Programas nuevos: se conectan a la salida predeterminada (donde ya sonaban).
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
            if self.outputs.is_empty() {
                warnings.push(Warning::new("no_outputs"));
            }
            if self.policy.is_none() && !self.outputs.is_empty() {
                warnings.push(Warning::new("no_policy"));
            }
            let auto_park = self
                .outputs
                .iter()
                .find(|d| {
                    let n = d.name.to_lowercase();
                    PARKING_HINTS.iter().any(|h| n.contains(h))
                })
                .map(|d| d.id.clone());
            let parking = match &m.cfg.parking {
                ParkingCfg::None => Parking::None,
                ParkingCfg::MuteSession => Parking::MuteSession,
                ParkingCfg::Device(id) if present(id) => Parking::Device(id.clone()),
                ParkingCfg::Device(_) => {
                    warnings.push(Warning::new("parking_missing"));
                    Parking::None
                }
            };

            let pb = m.patchbay();
            let mut needs_parking = Vec::new();
            for (key, (name, idx)) in &groups {
                let view = SourceView {
                    kind: SourceKind::App,
                    gain_pct: m.cfg.volume(key),
                    muted: m.cfg.muted(key),
                    outputs: pb.outputs_of(key).into_iter().filter(present).collect(),
                    fx: has_fx(&m.cfg, key, &pb.outputs_of(key)),
                };
                if parking == Parking::None && key != SYSTEM_KEY && (view.gain_pct > 100 || view.outputs.len() > 1) {
                    needs_parking.push(name.clone());
                }
                let action = if view.outputs.is_empty() && pb.has_any(key) && !view.muted {
                    Action::Fallback(fader_to_gain(view.gain_pct).min(1.0))
                } else {
                    // Con efectos y sin aparcamiento elegido: si hay un cable virtual (VB-Cable...) se usa
                    // él, que es lo fiable; si no, se silencia la sesión original (experimental).
                    let park = if view.fx && parking == Parking::None {
                        match &auto_park {
                            Some(id) if !view.outputs.contains(id) => Parking::Device(id.clone()),
                            _ => Parking::MuteSession,
                        }
                    } else {
                        parking.clone()
                    };
                    Action::Plan(plan_source(&view, &park, true))
                };
                let levels = view
                    .outputs
                    .iter()
                    .map(|o| fader_to_gain(m.cfg.link_level(key, o)))
                    .collect();
                todo.push(Todo {
                    key: key.clone(),
                    action,
                    idx: idx.clone(),
                    levels,
                });
            }
            if !needs_parking.is_empty() {
                // Si ya tiene VB-Cable o Voicemeeter, se le propone usarlo con un clic.
                let candidate = self.outputs.iter().find(|d| {
                    let n = d.name.to_lowercase();
                    PARKING_HINTS.iter().any(|h| n.contains(h))
                });
                match candidate {
                    Some(d) => warnings.push(Warning {
                        code: "parking_suggest",
                        name: Some(d.name.clone()),
                        id: Some(d.id.clone()),
                    }),
                    None => {
                        for n in needs_parking {
                            warnings.push(Warning::named("needs_parking", n));
                        }
                    }
                }
            }
            for key in &self.failed {
                let name = if key == MIC_KEY {
                    String::new()
                } else {
                    self.names.get(key).cloned().unwrap_or_default()
                };
                warnings.push(Warning {
                    code: "route_failed",
                    name: Some(name),
                    id: Some(key.clone()),
                });
            }

            let has_mic = !m.inputs.is_empty();
            let mic_view = SourceView {
                kind: SourceKind::Mic,
                gain_pct: m.cfg.volume(MIC_KEY),
                muted: m.cfg.muted(MIC_KEY) || !has_mic,
                outputs: pb.outputs_of(MIC_KEY).into_iter().filter(present).collect(),
                fx: has_fx(&m.cfg, MIC_KEY, &pb.outputs_of(MIC_KEY)),
            };
            mic_plan = plan_source(&mic_view, &Parking::None, m.cfg.monitor);
            mic_levels = mic_view
                .outputs
                .iter()
                .map(|o| fader_to_gain(m.cfg.link_level(MIC_KEY, o)))
                .collect();
            mic_fx = MicFx {
                denoise: m.cfg.mic_denoise,
                gate: m.cfg.mic_gate,
            };
            mic_device = m
                .cfg
                .mic_device
                .clone()
                .filter(|id| m.inputs.iter().any(|d| &d.id == id));
            // Plugins: se crea el gestor solo cuando hace falta el primero.
            if let Some(mgr) = self.fx.as_mut() {
                mgr.sync(&mut m);
            }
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
        let mut wanted: HashMap<String, (RouteSpec, f32, Vec<f32>)> = HashMap::new();
        for t in &todo {
            let system = t.key == SYSTEM_KEY;
            for &i in &t.idx {
                let pid = self.sessions[i].pid;
                match &t.action {
                    Action::Fallback(volume) => {
                        if !system {
                            self.set_policy(pid, None);
                        }
                        self.set_session(i, *volume, false);
                    }
                    Action::Plan(Plan::Silent) => self.set_session(i, 0.0, true),
                    Action::Plan(Plan::Direct { output, volume }) => {
                        if !system {
                            self.set_policy(pid, Some(output));
                        }
                        self.set_session(i, volume * t.levels.first().copied().unwrap_or(1.0), false);
                    }
                    Action::Plan(Plan::Engine { outputs, park, .. }) => match park {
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
                    Action::Plan(Plan::Hybrid {
                        primary,
                        primary_volume,
                        ..
                    }) => {
                        if !system {
                            self.set_policy(pid, Some(primary));
                        }
                        self.set_session(i, primary_volume * t.levels.first().copied().unwrap_or(1.0), false);
                    }
                }
            }
            if system {
                continue; // los sonidos del sistema no se pueden capturar por proceso
            }
            let Some(&first) = t.idx.first() else { continue };
            let source = Source::Process(self.sessions[first].pid);
            match &t.action {
                Action::Plan(Plan::Engine { outputs, gain, .. }) => {
                    wanted.insert(
                        t.key.clone(),
                        (
                            RouteSpec {
                                source,
                                outputs: outputs.clone(),
                            },
                            *gain,
                            t.levels.clone(),
                        ),
                    );
                }
                Action::Plan(Plan::Hybrid { extra, gain, .. }) => {
                    wanted.insert(
                        t.key.clone(),
                        (
                            RouteSpec {
                                source,
                                outputs: extra.clone(),
                            },
                            *gain,
                            t.levels.iter().skip(1).copied().collect(),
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
                        source: Source::Mic(mic_device, mic_fx),
                        outputs: outputs.clone(),
                    },
                    *gain,
                    mic_levels.clone(),
                ),
            );
        }
        let report = self.routing_report(&todo);
        // Queda en el registro cada vez que cambia (también cuando empieza o para el sonido), para poder
        // ver después qué pasaba aunque no se pueda abrir la ventana mientras suena un juego.
        if report != self.last_routing && self.last_routing_log.elapsed() >= Duration::from_secs(2) {
            crate::log(&format!("enrutado:\n{}", report.join("\n")));
            self.last_routing = report.clone();
            self.last_routing_log = Instant::now();
        }
        self.sync_routes(wanted);
        {
            let routed: BTreeSet<String> = self.routes.keys().cloned().collect();
            let mut m = self.shared.model.lock().unwrap_or_else(|p| p.into_inner());
            if m.fx_routed != routed {
                m.fx_routed = routed;
            }
            m.routing = report;
        }

        // Limpia cachés de procesos que ya no existen.
        let alive: Vec<u32> = self.sessions.iter().map(|s| s.pid).collect();
        self.applied_policy.retain(|pid, _| alive.contains(pid));
    }

    fn sync_routes(&mut self, wanted: HashMap<String, (RouteSpec, f32, Vec<f32>)>) {
        self.routes.retain(|k, _| wanted.contains_key(k));
        self.failed.retain(|k| wanted.contains_key(k));
        for (key, (spec, gain, levels)) in wanted {
            let (restart, was_failed) = match self.routes.get(&key) {
                Some(r) => (r.spec != spec || r.route.failed(), r.route.failed()),
                None => (true, false),
            };
            if was_failed {
                self.failed.insert(key.clone());
            }
            if !restart {
                self.routes[&key].route.set_gain(gain);
                self.routes[&key].route.set_levels(&levels);
                continue;
            }
            if let Some(t) = self.retry_at.get(&key) {
                if Instant::now() < *t {
                    continue;
                }
            }
            self.routes.remove(&key);
            if was_failed {
                self.retry_at.insert(key.clone(), Instant::now() + RETRY_AFTER);
            } else {
                self.retry_at.remove(&key);
                self.failed.remove(&key);
            }
            // Las cadenas de plugins de esta ruta: una para la fuente y una por cable.
            let rfx = match self.fx.as_mut() {
                Some(mgr) => RouteFx {
                    source: mgr.chain(&key),
                    cables: spec.outputs.iter().map(|o| mgr.cable_chain(&key, o)).collect(),
                },
                None => RouteFx::none(spec.outputs.len()),
            };
            let route = Route::start(spec.source.clone(), spec.outputs.clone(), gain, rfx);
            route.set_levels(&levels);
            self.routes.insert(key, LiveRoute { spec, route });
        }
    }

    /// Al salir: guarda el estado de los plugins que se han editado.
    fn collect_fx(&mut self) {
        if let Some(mgr) = self.fx.as_mut() {
            let mut m = self.shared.model.lock().unwrap_or_else(|p| p.into_inner());
            mgr.collect_now(&mut m.cfg);
            let cfg = m.cfg.clone();
            drop(m);
            cfg.save();
        }
    }

    fn set_policy(&mut self, pid: u32, device: Option<&String>) {
        // pid 0 son los sonidos del sistema: no tienen salida propia que cambiar.
        if pid == 0 {
            return;
        }
        let Some(p) = &self.policy else { return };
        if self
            .policy_failed
            .get(&pid)
            .is_some_and(|t| t.elapsed() < Duration::from_secs(30))
        {
            return;
        }
        let want = device.cloned();
        if self.applied_policy.get(&pid) == Some(&want) {
            // Windows puede olvidar la salida de un programa (el programa reabre su sonido, la GoXLR
            // se reconecta...). Cada 5 s se comprueba y, si se ha perdido, se vuelve a poner.
            let due = self
                .policy_checked
                .get(&pid)
                .map_or(true, |t| t.elapsed() >= Duration::from_secs(5));
            if want.is_none() || !due {
                return;
            }
            self.policy_checked.insert(pid, Instant::now());
            if p.get_app_output(pid).is_some() {
                return;
            }
            if self.lost_logs < 20 {
                self.lost_logs += 1;
                crate::log(&format!("la salida de pid {pid} se había perdido; se vuelve a poner"));
            }
        }
        match p.set_app_output(pid, want.as_deref()) {
            Ok(()) => {
                self.applied_policy.insert(pid, want);
                self.policy_checked.insert(pid, Instant::now());
            }
            Err(e) => {
                self.policy_failed.insert(pid, Instant::now());
                crate::log(&format!("salida de pid {pid}: {e}"));
            }
        }
    }

    /// Pone volumen y silencio solo si la sesión no los tiene ya. Se mira el estado real de Windows:
    /// una sesión nueva (otro dispositivo, el programa reabre el sonido) empieza con sus propios valores.
    fn set_session(&mut self, idx: usize, volume: f32, mute: bool) {
        let s = &self.sessions[idx];
        let volume = volume.clamp(0.0, 1.0);
        if let Some((v, m)) = s.get() {
            if m == mute && (v - volume).abs() < 0.002 {
                return;
            }
        }
        s.set(volume, mute);
    }

    /// Una línea por programa para el informe de diagnóstico: qué plan tiene, a qué salida debería
    /// ir, a cuál va realmente según Windows y cómo están sus sesiones.
    fn routing_report(&self, todo: &[Todo]) -> Vec<String> {
        let name_of = |id: &str| -> String {
            self.outputs
                .iter()
                .find(|d| d.id == id)
                .map(|d| d.name.clone())
                .unwrap_or_else(|| format!("?({id})"))
        };
        let mut out = Vec::new();
        for t in todo {
            if t.key == SYSTEM_KEY {
                continue;
            }
            let plan = match &t.action {
                Action::Fallback(_) => "fallback (outputs missing)".to_string(),
                Action::Plan(Plan::Silent) => "silent".to_string(),
                Action::Plan(Plan::Direct { output, .. }) => format!("direct -> {}", name_of(output)),
                Action::Plan(Plan::Engine { outputs, park, .. }) => {
                    let o: Vec<String> = outputs.iter().map(|o| name_of(o)).collect();
                    let park = match park {
                        Parking::None => "none".to_string(),
                        Parking::MuteSession => "mute session".to_string(),
                        Parking::Device(id) => name_of(id),
                    };
                    format!("engine -> {} (original parked: {park})", o.join(" + "))
                }
                Action::Plan(Plan::Hybrid { primary, extra, .. }) => {
                    let o: Vec<String> = extra.iter().map(|o| name_of(o)).collect();
                    format!("hybrid -> {} + {}", name_of(primary), o.join(" + "))
                }
            };
            let mut line = format!("{}: {plan}", t.key.trim_start_matches("app:"));
            for &i in &t.idx {
                let s = &self.sessions[i];
                let actual = self
                    .policy
                    .as_ref()
                    .and_then(|p| p.get_app_output(s.pid))
                    .map(|id| name_of(&id))
                    .unwrap_or_else(|| "Windows default".into());
                let st = match s.get() {
                    Some((v, m)) => format!("vol {:.0}%{}", v * 100.0, if m { " MUTED" } else { "" }),
                    None => "vol ?".into(),
                };
                line.push_str(&format!(
                    "\n    pid {}: Windows sends it to [{actual}], session {st}, audio: {}",
                    s.pid,
                    if s.peak() > 0.01 { "yes" } else { "no" }
                ));
            }
            out.push(line);
        }
        out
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
        let (pb, cfg) = {
            let m = self.shared.model.lock().unwrap_or_else(|p| p.into_inner());
            (m.patchbay(), m.cfg.clone())
        };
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
            let vol = fader_to_gain(cfg.volume(&key)).min(1.0);
            let silent = cfg.muted(&key) || (first.is_none() && !pb.has_any(&key));
            self.set_session(i, vol, silent);
        }
        cfg.save();
    }
}
