//! Ajustes guardados en %APPDATA%\MegaMixer\config.json.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", content = "device", rename_all = "snake_case")]
pub enum ParkingCfg {
    None,
    MuteSession,
    Device(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Binding {
    /// Canal de la GoXLR ("System", "Game", ...).
    pub channel: String,
    /// "app:discord.exe", "mic" o "out:<id de dispositivo>".
    pub target: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MidiKindCfg {
    Cc,
    Note,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MidiAction {
    /// Un fader o potenciómetro mueve el volumen.
    Volume,
    /// Un botón silencia o activa.
    Mute,
}

/// Un control de un controlador MIDI asignado a una fuente o salida.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MidiBinding {
    pub kind: MidiKindCfg,
    /// 0..=15.
    pub channel: u8,
    pub number: u8,
    pub action: MidiAction,
    /// "app:discord.exe", "mic" o "out:<id de dispositivo>".
    pub target: String,
}

impl MidiBinding {
    pub fn control(&self) -> mega_core::midi::MidiControl {
        mega_core::midi::MidiControl {
            kind: match self.kind {
                MidiKindCfg::Cc => mega_core::midi::MidiKind::Cc,
                MidiKindCfg::Note => mega_core::midi::MidiKind::Note,
            },
            channel: self.channel,
            number: self.number,
        }
    }
}

/// Una escena guarda cables, volúmenes y silencios para cambiar de golpe ("Jugando", "Directo"...).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Scene {
    pub name: String,
    pub links: Vec<(String, String)>,
    pub volumes: BTreeMap<String, u16>,
    pub mutes: BTreeSet<String>,
    pub monitor: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HotkeyAction {
    /// Silenciar / activar una fuente o salida.
    ToggleMute {
        target: String,
    },
    VolumeUp {
        target: String,
    },
    VolumeDown {
        target: String,
    },
    /// Cambiar a una escena por su nombre.
    Scene {
        name: String,
    },
    /// Enseñar / esconder la ventana.
    ToggleWindow,
}

/// Atajo de teclado global (funciona aunque la ventana esté escondida o haya un juego delante).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Hotkey {
    /// Formato "Ctrl+Alt+KeyM" (nombres de tecla de la web: KeyM, Digit1, F5, ArrowUp...).
    pub keys: String,
    pub action: HotkeyAction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub visible_outputs: Vec<String>,
    pub links: Vec<(String, String)>,
    /// Volumen de cada fuente, 0..=200.
    pub volumes: BTreeMap<String, u16>,
    pub mutes: BTreeSet<String>,
    pub known_apps: BTreeSet<String>,
    pub monitor: bool,
    pub mic_device: Option<String>,
    pub parking: ParkingCfg,
    pub start_minimized: bool,
    pub goxlr_enabled: bool,
    pub goxlr_bindings: Vec<Binding>,
    /// Último nombre conocido de cada salida (para mostrarlo aunque esté desconectada).
    pub output_names: BTreeMap<String, String>,
    /// "es", "en"... `None` = el idioma de Windows.
    pub language: Option<String>,
    pub midi_enabled: bool,
    pub midi_bindings: Vec<MidiBinding>,
    pub scenes: Vec<Scene>,
    pub hotkeys: Vec<Hotkey>,
    /// Supresión de ruido del micrófono (en las salidas a las que se conecta).
    pub mic_denoise: bool,
    /// Puerta de ruido del micrófono.
    pub mic_gate: bool,
    /// Vista compacta: solo los faders.
    pub compact: bool,
    /// Buscar versiones nuevas en GitHub al arrancar.
    pub check_updates: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            visible_outputs: Vec::new(),
            links: Vec::new(),
            volumes: BTreeMap::new(),
            mutes: BTreeSet::new(),
            known_apps: BTreeSet::new(),
            monitor: false,
            mic_device: None,
            parking: ParkingCfg::None,
            start_minimized: true,
            goxlr_enabled: true,
            goxlr_bindings: Vec::new(),
            output_names: BTreeMap::new(),
            language: None,
            midi_enabled: true,
            midi_bindings: Vec::new(),
            scenes: Vec::new(),
            hotkeys: Vec::new(),
            mic_denoise: false,
            mic_gate: false,
            compact: false,
            check_updates: true,
        }
    }
}

impl Config {
    pub fn volume(&self, key: &str) -> u16 {
        self.volumes.get(key).copied().unwrap_or(100)
    }

    pub fn muted(&self, key: &str) -> bool {
        self.mutes.contains(key)
    }

    /// Guarda el estado actual como escena (si ya existe con ese nombre, la reemplaza).
    pub fn save_scene(&mut self, name: &str) {
        let scene = Scene {
            name: name.to_string(),
            links: self.links.clone(),
            volumes: self.volumes.clone(),
            mutes: self.mutes.clone(),
            monitor: self.monitor,
        };
        match self.scenes.iter_mut().find(|s| s.name == name) {
            Some(s) => *s = scene,
            None => self.scenes.push(scene),
        }
    }

    /// Aplica una escena. Las salidas que use pasan a estar visibles.
    pub fn apply_scene(&mut self, name: &str) -> bool {
        let Some(s) = self.scenes.iter().find(|s| s.name == name).cloned() else {
            return false;
        };
        self.links = s.links;
        self.volumes = s.volumes;
        self.mutes = s.mutes;
        self.monitor = s.monitor;
        for (_, o) in &self.links {
            if !self.visible_outputs.contains(o) {
                self.visible_outputs.push(o.clone());
            }
        }
        true
    }

    fn path() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("MegaMixer").join("config.json")
    }

    pub fn exists() -> bool {
        Self::path().exists()
    }

    pub fn load() -> Config {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        if let Ok(json) = serde_json::to_string_pretty(self) {
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

pub fn log_path() -> PathBuf {
    Config::path().with_file_name("mega-mixer.log")
}
