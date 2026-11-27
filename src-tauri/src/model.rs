//! Estado compartido entre la interfaz, el motor de audio, la GoXLR y los controladores MIDI.
//!
//! Los textos que ve el usuario no se escriben aquí: se mandan códigos (avisos, errores) y la
//! interfaz los traduce al idioma de cada persona.
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Mutex;

use mega_core::goxlr::{channel_for_device, ALL_CHANNELS};
use mega_core::patchbay::{LinkError, PatchBay};

use crate::config::{Binding, Config, MidiAction, MidiBinding, ParkingCfg};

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
}

pub struct Shared {
    pub model: Mutex<Model>,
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
    }

    pub fn remove_output(&mut self, id: &str) -> Vec<(String, String)> {
        let mut pb = self.patchbay();
        let gone = pb.remove_output(id);
        self.cfg.links = pb.links().to_vec();
        self.cfg.visible_outputs.retain(|o| o != id);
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
            monitor: self.cfg.monitor,
            settings: SettingsDto {
                autostart: self.autostart,
                start_minimized: self.cfg.start_minimized,
                parking: self.cfg.parking.clone(),
                mic_device: self.cfg.mic_device.clone(),
                language: self.cfg.language.clone(),
                system_language: self.system_language.clone(),
            },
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
            warnings: self.warnings.clone(),
        }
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
    pub monitor: bool,
    pub settings: SettingsDto,
    pub goxlr: GoxlrDto,
    pub midi: MidiDto,
    pub warnings: Vec<Warning>,
}
