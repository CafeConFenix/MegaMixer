//! Estado compartido entre la interfaz, el motor de audio, la GoXLR y los controladores MIDI.
//!
//! Los textos que ve el usuario no se escriben aquí: se mandan códigos (avisos, errores) y la
//! interfaz los traduce al idioma de cada persona.
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use mega_core::goxlr::{channel_for_device, ALL_CHANNELS};
use mega_core::patchbay::{LinkError, PatchBay};

use crate::config::{link_key, Binding, Config, Hotkey, MidiAction, MidiBinding, ParkingCfg};

pub const MIC_KEY: &str = "mic";
pub const OUT_PREFIX: &str = "out:";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppLive {
    pub key: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct GoxlrLive {
    pub connected: bool,
    pub serial: Option<String>,
    /// Canal → volumen en % (0..=100).
    pub volumes: BTreeMap<String, u16>,
    /// Canales silenciados en la mesa.
    pub muted: std::collections::BTreeSet<String>,
}

/// Aviso para la interfaz. `code` se traduce allí; `name` e `id` son datos opcionales.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Warning {
    pub code: &'static str,
    pub name: Option<String>,
    pub id: Option<String>,
}

impl Warning {
    pub fn new(code: &'static str) -> Self {
        Warning {
            code,
            name: None,
            id: None,
        }
    }
    pub fn named(code: &'static str, name: impl Into<String>) -> Self {
        Warning {
            code,
            name: Some(name.into()),
            id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LearnRequest {
    pub target: String,
    pub action: MidiAction,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MidiLive {
    /// Controladores MIDI conectados ahora mismo.
    pub ports: Vec<String>,
    /// Esperando a que el usuario mueva un control para asignarlo.
    pub learning: Option<LearnRequest>,
}

/// Estado en vivo de un plugin (cargándose, listo, fallado).
#[derive(Debug, Clone, PartialEq)]
pub struct FxLive {
    /// "loading", "ready", "failed" (se apartó al fallar) o "error" (no se pudo cargar).
    pub status: &'static str,
    pub has_editor: bool,
    pub error: Option<String>,
    /// Qué pasa con el audio: "none" (no llega nada), "same" (llega y sale igual), "changed" (lo modifica), "busy".
    pub audio: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FxSlotDto {
    pub uid: u64,
    pub name: String,
    pub bypass: bool,
    pub status: &'static str,
    pub has_editor: bool,
    pub error: Option<String>,
    pub audio: &'static str,
}

#[derive(Default)]
pub struct Model {
    pub cfg: Config,
    pub apps: Vec<AppLive>,
    pub outputs: Vec<DeviceInfo>,
    pub inputs: Vec<DeviceInfo>,
    /// Volumen y mute que tiene cada salida en Windows.
    pub out_levels: BTreeMap<String, (u16, bool)>,
    pub goxlr: GoxlrLive,
    pub midi: MidiLive,
    pub warnings: Vec<Warning>,
    pub autostart: bool,
    /// Idioma de Windows ("es", "en"...), por si el usuario no ha elegido uno.
    pub system_language: String,
    /// Hay cambios de configuración pendientes de guardar.
    pub cfg_dirty: bool,
    /// Icono de cada programa como `data:image/png;base64,...`.
    pub icons: BTreeMap<String, String>,
    /// Estado de cada plugin cargado (por uid).
    pub fx_live: BTreeMap<u64, FxLive>,
    /// Efectos VST3 instalados (se rellena al pedir una búsqueda).
    pub fx_catalog: Vec<mega_fx::FxInfo>,
    pub fx_scanning: bool,
    pub fx_scanned: bool,
    /// Atajos que Windows no ha dejado registrar (ya los usa otro programa).
    pub hotkey_errors: Vec<String>,
    /// Plugins cuyo editor se ha abierto: su estado puede haber cambiado y hay que guardarlo.
    pub fx_opened: Vec<u64>,
    /// Fuentes cuyo audio pasa ahora mismo por Mega Mixer (tienen una copia en marcha).
    pub fx_routed: std::collections::BTreeSet<String>,
    /// La última vez no se cerró bien: los plugins han arrancado desactivados.
    pub fx_safe: bool,
    /// Plugins retenidos tras un cierre brusco: no se cargan hasta que el usuario los active.
    pub fx_hold: std::collections::BTreeSet<u64>,
    /// Una línea por programa: plan, salida pedida y salida real en Windows (para el informe de diagnóstico).
    pub routing: Vec<String>,
}

pub struct Shared {
    pub model: Mutex<Model>,
    /// La ventana se ve (no está escondida ni minimizada). Si no, el motor no mide ni avisa a la interfaz.
    pub ui_visible: AtomicBool,
    /// Anfitrión de plugins VST3; solo se crea al usar el primer efecto.
    pub fx_host: std::sync::OnceLock<Arc<mega_fx::Host>>,
}

impl Shared {
    pub fn fx_host(&self) -> Arc<mega_fx::Host> {
        self.fx_host.get_or_init(|| Arc::new(mega_fx::Host::start())).clone()
    }
}

impl Model {
    pub fn patchbay(&self) -> PatchBay {
        PatchBay::from_links(self.cfg.links.clone())
    }

    /// Error como código traducible: "already_linked" o "too_many_outputs".
    pub fn connect(&mut self, source: &str, output: &str) -> Result<(), String> {
        let mut pb = self.patchbay();
        pb.connect(source, output).map_err(|e| match e {
            LinkError::AlreadyLinked => "already_linked".to_string(),
            LinkError::TooManyOutputs => "too_many_outputs".to_string(),
        })?;
        self.cfg.links = pb.links().to_vec();
        if !self.cfg.visible_outputs.iter().any(|o| o == output) {
            self.cfg.visible_outputs.push(output.to_string());
        }
        Ok(())
    }

    pub fn disconnect(&mut self, source: &str, output: &str) {
        let mut pb = self.patchbay();
        pb.disconnect(source, output);
        self.cfg.links = pb.links().to_vec();
        self.cfg.link_levels.remove(&link_key(source, output));
    }

    /// Nivel de envío de un cable (0..=100 %). 100 = sin atenuar.
    pub fn set_link_level(&mut self, source: &str, output: &str, value: u16) {
        if !self.cfg.links.iter().any(|(s, o)| s == source && o == output) {
            return;
        }
        let key = link_key(source, output);
        match value.min(100) {
            100 => self.cfg.link_levels.remove(&key),
            v => self.cfg.link_levels.insert(key, v),
        };
    }

    pub fn remove_output(&mut self, id: &str) -> Vec<(String, String)> {
        let mut pb = self.patchbay();
        let gone = pb.remove_output(id);
        self.cfg.links = pb.links().to_vec();
        self.cfg.visible_outputs.retain(|o| o != id);
        for (s, _) in &gone {
            self.cfg.link_levels.remove(&link_key(s, id));
            self.cfg.fx.remove(&link_key(s, id));
        }
        let target = format!("{OUT_PREFIX}{id}");
        self.cfg.goxlr_bindings.retain(|b| b.target != target);
        self.cfg.midi_bindings.retain(|b| b.target != target);
        gone
    }

    /// Nombre actual, o el último conocido si la salida está desconectada.
    pub fn output_name(&self, id: &str) -> Option<String> {
        self.outputs
            .iter()
            .find(|d| d.id == id)
            .map(|d| d.name.clone())
            .or_else(|| self.cfg.output_names.get(id).cloned())
    }

    /// Canal de la GoXLR que corresponde a una salida, si la GoXLR Utility está conectada.
    pub fn goxlr_channel_of(&self, output_id: &str) -> Option<&'static str> {
        if !self.cfg.goxlr_enabled || !self.goxlr.connected {
            return None;
        }
        self.outputs
            .iter()
            .find(|d| d.id == output_id)
            .and_then(|d| channel_for_device(&d.name))
    }

    /// Mute actual de una fuente o salida (para que un botón MIDI lo alterne).
    pub fn is_muted(&self, target: &str) -> bool {
        match target.strip_prefix(OUT_PREFIX) {
            Some(id) => self.out_levels.get(id).map(|l| l.1).unwrap_or(false),
            None => self.cfg.muted(target),
        }
    }

    /// Volumen actual de una fuente (0..=200) o salida (0..=100).
    pub fn current_volume(&self, target: &str) -> u16 {
        match target.strip_prefix(OUT_PREFIX) {
            Some(id) => match self.goxlr_channel_of(id).and_then(|ch| self.goxlr.volumes.get(ch)) {
                Some(v) => *v,
                None => self.out_levels.get(id).map(|l| l.0).unwrap_or(100),
            },
            None => self.cfg.volume(target),
        }
    }

    /// Hay micrófono (o el usuario ya tenía cables del micrófono y puede volver a enchufarlo).
    pub fn show_mic(&self) -> bool {
        !self.inputs.is_empty() || self.patchbay().has_any(MIC_KEY)
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut sources: Vec<SourceDto> = self
            .apps
            .iter()
            .map(|a| {
                let system = a.key == crate::SYSTEM_KEY;
                SourceDto {
                    key: a.key.clone(),
                    name: a.name.clone(),
                    sub: if system {
                        None
                    } else {
                        Some(a.key.trim_start_matches("app:").to_string())
                    },
                    kind: if system { "system" } else { "app" },
                    vol: self.cfg.volume(&a.key),
                    max: mega_core::gain::MAX_FADER,
                    mute: self.cfg.muted(&a.key),
                    icon: self.icons.get(&a.key).cloned(),
                }
            })
            .collect();
        if self.show_mic() {
            let mic_name = match &self.cfg.mic_device {
                Some(id) => self.inputs.iter().find(|d| &d.id == id).map(|d| d.name.clone()),
                None => self.inputs.iter().find(|d| d.is_default).map(|d| d.name.clone()),
            };
            sources.push(SourceDto {
                key: MIC_KEY.into(),
                name: String::new(),
                sub: mic_name,
                kind: "mic",
                vol: self.cfg.volume(MIC_KEY),
                max: mega_core::gain::MAX_FADER,
                mute: self.cfg.muted(MIC_KEY),
                icon: None,
            });
        }

        let outputs = self
            .cfg
            .visible_outputs
            .iter()
            .map(|id| {
                let present = self.outputs.iter().any(|d| &d.id == id);
                let goxlr = self.goxlr_channel_of(id).map(|c| c.to_string());
                let (mut vol, mute) = self.out_levels.get(id).copied().unwrap_or((100, false));
                if let Some(ch) = &goxlr {
                    if let Some(v) = self.goxlr.volumes.get(ch) {
                        vol = *v;
                    }
                }
                OutputDto {
                    id: id.clone(),
                    name: self.output_name(id),
                    vol,
                    mute,
                    goxlr,
                    present,
                }
            })
            .collect();

        let midi_bindings = self
            .cfg
            .midi_bindings
            .iter()
            .map(|b| MidiBindingDto {
                label: b.control().label(),
                binding: b.clone(),
            })
            .collect();

        Snapshot {
            sources,
            outputs,
            devices: self.outputs.clone(),
            inputs: self.inputs.clone(),
            links: self.cfg.links.clone(),
            levels: self
                .cfg
                .link_levels
                .iter()
                .filter_map(|(k, v)| k.split_once('\u{1f}').map(|(s, o)| (s.to_string(), o.to_string(), *v)))
                .collect(),
            monitor: self.cfg.monitor,
            order: self.cfg.order.clone(),
            settings: SettingsDto {
                autostart: self.autostart,
                start_minimized: self.cfg.start_minimized,
                parking: self.cfg.parking.clone(),
                mic_device: self.cfg.mic_device.clone(),
                language: self.cfg.language.clone(),
                system_language: self.system_language.clone(),
                mic_denoise: self.cfg.mic_denoise,
                mic_gate: self.cfg.mic_gate,
                compact: self.cfg.compact,
                check_updates: self.cfg.check_updates,
                version: env!("CARGO_PKG_VERSION"),
                arch: std::env::consts::ARCH,
            },
            fx: self
                .cfg
                .fx
                .iter()
                .map(|(k, chain)| {
                    let slots = chain
                        .iter()
                        .map(|s| {
                            let live = self.fx_live.get(&s.uid);
                            FxSlotDto {
                                uid: s.uid,
                                name: s.name.clone(),
                                bypass: s.bypass || self.fx_hold.contains(&s.uid),
                                status: live.map_or("loading", |l| l.status),
                                has_editor: live.is_some_and(|l| l.has_editor),
                                error: live.and_then(|l| l.error.clone()),
                                audio: live.map_or("none", |l| l.audio),
                            }
                        })
                        .collect();
                    (k.clone(), slots)
                })
                .collect(),
            fx_catalog: self.fx_catalog.clone(),
            fx_scanning: self.fx_scanning,
            fx_scanned: self.fx_scanned,
            fx_routed: self.fx_routed.iter().cloned().collect(),
            fx_safe: self.fx_safe,
            fx_folders: self.cfg.fx_folders.clone(),
            scenes: self.cfg.scenes.iter().map(|s| s.name.clone()).collect(),
            hotkeys: self.cfg.hotkeys.clone(),
            hotkey_errors: self.hotkey_errors.clone(),
            goxlr: GoxlrDto {
                enabled: self.cfg.goxlr_enabled,
                live: self.goxlr.clone(),
                bindings: self.cfg.goxlr_bindings.clone(),
                channels: ALL_CHANNELS.iter().map(|c| c.to_string()).collect(),
            },
            midi: MidiDto {
                enabled: self.cfg.midi_enabled,
                live: self.midi.clone(),
                bindings: midi_bindings,
            },
            warnings: self.warning_list(),
        }
    }

    /// Avisos del motor más los que dependen de la GoXLR: un canal silenciado en la mesa con programas enlazados.
    fn warning_list(&self) -> Vec<Warning> {
        let mut w = self.warnings.clone();
        for d in &self.outputs {
            let Some(ch) = self.goxlr_channel_of(&d.id) else {
                continue;
            };
            if self.goxlr.muted.contains(ch) && self.cfg.links.iter().any(|(_, o)| o == &d.id) {
                w.push(Warning::named("goxlr_muted", ch));
            }
        }
        w
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SourceDto {
    pub key: String,
    /// Vacío para el micrófono y "Sistema": la interfaz pone el nombre traducido.
    pub name: String,
    pub sub: Option<String>,
    pub kind: &'static str,
    pub vol: u16,
    pub max: u16,
    pub mute: bool,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OutputDto {
    pub id: String,
    pub name: Option<String>,
    pub vol: u16,
    pub mute: bool,
    pub goxlr: Option<String>,
    pub present: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SettingsDto {
    pub autostart: bool,
    pub start_minimized: bool,
    pub parking: ParkingCfg,
    pub mic_device: Option<String>,
    pub language: Option<String>,
    pub system_language: String,
    pub mic_denoise: bool,
    pub mic_gate: bool,
    pub compact: bool,
    pub check_updates: bool,
    pub version: &'static str,
    /// "x86_64" o "aarch64": para descargar el instalador que toca.
    pub arch: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GoxlrDto {
    pub enabled: bool,
    pub live: GoxlrLive,
    pub bindings: Vec<Binding>,
    pub channels: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MidiBindingDto {
    #[serde(flatten)]
    pub binding: MidiBinding,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MidiDto {
    pub enabled: bool,
    pub live: MidiLive,
    pub bindings: Vec<MidiBindingDto>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Snapshot {
    pub sources: Vec<SourceDto>,
    pub outputs: Vec<OutputDto>,
    pub devices: Vec<DeviceInfo>,
    pub inputs: Vec<DeviceInfo>,
    pub links: Vec<(String, String)>,
    /// Cables con nivel por debajo de 100: (fuente, salida, nivel).
    pub levels: Vec<(String, String, u16)>,
    pub order: Vec<String>,
    pub monitor: bool,
    pub settings: SettingsDto,
    pub goxlr: GoxlrDto,
    pub midi: MidiDto,
    pub warnings: Vec<Warning>,
    pub scenes: Vec<String>,
    pub hotkeys: Vec<Hotkey>,
    pub hotkey_errors: Vec<String>,
    /// Cadenas de plugins: clave = fuente o cable (fuente, U+001F, salida).
    pub fx: BTreeMap<String, Vec<FxSlotDto>>,
    pub fx_catalog: Vec<mega_fx::FxInfo>,
    pub fx_scanning: bool,
    pub fx_scanned: bool,
    pub fx_routed: Vec<String>,
    pub fx_safe: bool,
    pub fx_folders: Vec<String>,
}
