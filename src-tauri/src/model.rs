//! Estado compartido entre la interfaz, el motor de audio y la GoXLR.
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Mutex;

use mega_core::goxlr::{channel_for_device, ALL_CHANNELS};
use mega_core::patchbay::{LinkError, PatchBay};

use crate::config::{Binding, Config, ParkingCfg};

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

#[derive(Default)]
pub struct Model {
    pub cfg: Config,
    pub apps: Vec<AppLive>,
    pub outputs: Vec<DeviceInfo>,
    pub inputs: Vec<DeviceInfo>,
    /// Volumen y mute que tiene cada salida en Windows.
    pub out_levels: BTreeMap<String, (u16, bool)>,
    pub goxlr: GoxlrLive,
    pub warnings: Vec<String>,
    pub autostart: bool,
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

    pub fn connect(&mut self, source: &str, output: &str) -> Result<(), String> {
        let mut pb = self.patchbay();
        pb.connect(source, output).map_err(|e| match e {
            LinkError::AlreadyLinked => "Ya estaba conectado".to_string(),
            LinkError::TooManyOutputs => "Cada fuente puede sonar en 3 salidas como máximo".to_string(),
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
        self.cfg
            .goxlr_bindings
            .retain(|b| b.target != format!("{OUT_PREFIX}{id}"));
        gone
    }

    pub fn output_name(&self, id: &str) -> String {
        self.outputs
            .iter()
            .find(|d| d.id == id)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| "Salida desconectada".into())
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

    pub fn snapshot(&self) -> Snapshot {
        let mut sources: Vec<SourceDto> = self
            .apps
            .iter()
            .map(|a| SourceDto {
                key: a.key.clone(),
                name: a.name.clone(),
                sub: if a.key == crate::SYSTEM_KEY {
                    "Sonidos de Windows".into()
                } else {
                    a.key.trim_start_matches("app:").to_string()
                },
                kind: if a.key == crate::SYSTEM_KEY { "system" } else { "app" },
                vol: self.cfg.volume(&a.key),
                max: 200,
                mute: self.cfg.muted(&a.key),
            })
            .collect();
        let mic_name = match &self.cfg.mic_device {
            Some(id) => self.inputs.iter().find(|d| &d.id == id).map(|d| d.name.clone()),
            None => self.inputs.iter().find(|d| d.is_default).map(|d| d.name.clone()),
        };
        sources.push(SourceDto {
            key: MIC_KEY.into(),
            name: "Micrófono".into(),
            sub: mic_name.unwrap_or_else(|| "Sin micrófono".into()),
            kind: "mic",
            vol: self.cfg.volume(MIC_KEY),
            max: 200,
            mute: self.cfg.muted(MIC_KEY),
        });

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
            },
            goxlr: GoxlrDto {
                enabled: self.cfg.goxlr_enabled,
                live: self.goxlr.clone(),
                bindings: self.cfg.goxlr_bindings.clone(),
                channels: ALL_CHANNELS.iter().map(|c| c.to_string()).collect(),
            },
            warnings: self.warnings.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SourceDto {
    pub key: String,
    pub name: String,
    pub sub: String,
    pub kind: &'static str,
    pub vol: u16,
    pub max: u16,
    pub mute: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OutputDto {
    pub id: String,
    pub name: String,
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
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GoxlrDto {
    pub enabled: bool,
    pub live: GoxlrLive,
    pub bindings: Vec<Binding>,
    pub channels: Vec<String>,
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
    pub warnings: Vec<String>,
}
