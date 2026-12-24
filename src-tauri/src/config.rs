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

/// Un plugin VST3 dentro de una cadena.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct FxSlotCfg {
    /// Identificador estable (sirve para saber qué plugin está cargado y guardar su estado).
    pub uid: u64,
    pub path: String,
    pub class_id: String,
    pub name: String,
    pub bypass: bool,
    /// Estado del plugin en base64; vacío = ajustes por defecto.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub state: String,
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
    /// Nivel de cada cable (0..=100); los que no aparecen están al 100 %.
    pub link_levels: BTreeMap<String, u16>,
    /// Cadenas de plugins (clave: fuente o cable).
    pub fx: BTreeMap<String, Vec<FxSlotCfg>>,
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
    /// Nivel de envío de cada cable (fuente → salida), 0..=100. Sin entrada = 100.
    pub link_levels: BTreeMap<String, u16>,
    pub known_apps: BTreeSet<String>,
    /// Orden elegido por el usuario para programas y salidas (claves de fuente e ids de salida).
    pub order: Vec<String>,
    pub monitor: bool,
    pub mic_device: Option<String>,
    pub parking: ParkingCfg,
    pub start_minimized: bool,
    /// El usuario quiere que arranque con Windows (se vuelve a registrar en cada inicio).
    pub autostart_wanted: bool,
    /// Migraciones de ajustes ya aplicadas (1: reactivar plugins que un modo seguro antiguo dejó apagados).
    pub fx_fix: u8,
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
    /// Cadenas de plugins VST3. La clave es una fuente ("app:discord.exe", "mic") o un cable
    /// (`link_key(fuente, salida)`); los plugins se aplican en orden.
    pub fx: BTreeMap<String, Vec<FxSlotCfg>>,
    /// Carpetas extra donde buscar plugins VST3 (además de las estándar de Windows).
    pub fx_folders: Vec<String>,
    pub next_fx_uid: u64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            visible_outputs: Vec::new(),
            links: Vec::new(),
            volumes: BTreeMap::new(),
            mutes: BTreeSet::new(),
            link_levels: BTreeMap::new(),
            known_apps: BTreeSet::new(),
            order: Vec::new(),
            monitor: false,
            mic_device: None,
            parking: ParkingCfg::None,
            start_minimized: true,
            autostart_wanted: true,
            fx_fix: 0,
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
            fx: BTreeMap::new(),
            fx_folders: Vec::new(),
            next_fx_uid: 1,
        }
    }
}

/// Clave de un cable en `link_levels`.
pub fn link_key(source: &str, output: &str) -> String {
    format!("{source}\u{1f}{output}")
}

impl Config {
    pub fn volume(&self, key: &str) -> u16 {
        self.volumes.get(key).copied().unwrap_or(100)
    }

    pub fn link_level(&self, source: &str, output: &str) -> u16 {
        self.link_levels.get(&link_key(source, output)).copied().unwrap_or(100)
    }

    /// ¿Hay algún plugin activo (sin bypass) en la cadena `target`?
    pub fn fx_active(&self, target: &str) -> bool {
        self.fx.get(target).is_some_and(|c| c.iter().any(|s| !s.bypass))
    }

    /// Añade un plugin al final de la cadena y devuelve su identificador.
    pub fn add_fx(&mut self, target: &str, path: &str, class_id: &str, name: &str) -> u64 {
        let uid = self.next_fx_uid.max(1);
        self.next_fx_uid = uid + 1;
        self.fx.entry(target.to_string()).or_default().push(FxSlotCfg {
            uid,
            path: path.to_string(),
            class_id: class_id.to_string(),
            name: name.to_string(),
            bypass: false,
            state: String::new(),
        });
        uid
    }

    pub fn fx_slot_mut(&mut self, uid: u64) -> Option<&mut FxSlotCfg> {
        self.fx.values_mut().flatten().find(|s| s.uid == uid)
    }

    pub fn remove_fx(&mut self, uid: u64) {
        for chain in self.fx.values_mut() {
            chain.retain(|s| s.uid != uid);
        }
        self.fx.retain(|_, c| !c.is_empty());
    }

    /// Mueve un plugin una posición (`-1` hacia el principio, `1` hacia el final).
    pub fn move_fx(&mut self, uid: u64, dir: i32) {
        for chain in self.fx.values_mut() {
            if let Some(i) = chain.iter().position(|s| s.uid == uid) {
                let j = i as i64 + dir.signum() as i64;
                if j >= 0 && (j as usize) < chain.len() {
                    chain.swap(i, j as usize);
                }
                return;
            }
        }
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
            link_levels: self.link_levels.clone(),
            fx: self.fx.clone(),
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
        self.link_levels = s.link_levels;
        // Los plugins de la escena se cargan de nuevo (con el estado que tenían al guardarla).
        self.fx = s.fx;
        for slot in self.fx.values_mut().flatten() {
            slot.uid = self.next_fx_uid;
            self.next_fx_uid += 1;
        }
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

    fn dir() -> PathBuf {
        Self::path()
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// Marca el arranque. Devuelve `true` si la vez anterior no terminó bien (el archivo `running.lock`
    /// sigue ahí) o si es la primera vez con esta protección: entonces los plugins no se cargan solos.
    pub fn guard_start() -> bool {
        let dir = Self::dir();
        let _ = std::fs::create_dir_all(&dir);
        let lock = dir.join("running.lock");
        let boot = boot_epoch();
        // Apagar o reiniciar el PC mata el programa sin salida limpia: no es un fallo. Solo cuenta
        // como cierre brusco si el archivo es de este mismo arranque de Windows.
        let crashed = std::fs::read_to_string(&lock)
            .ok()
            .and_then(|s| s.split_whitespace().nth(1).and_then(|b| b.parse::<i64>().ok()))
            .is_some_and(|b| (b - boot).abs() <= 10);
        let _ = std::fs::write(&lock, format!("{} {boot}", std::process::id()));
        crashed
    }

    /// Salida limpia: borra la marca de arranque.
    pub fn guard_end() {
        let _ = std::fs::remove_file(Self::dir().join("running.lock"));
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

/// Momento (segundos Unix) en que arrancó Windows; 0 fuera de Windows.
fn boot_epoch() -> i64 {
    #[cfg(windows)]
    {
        let up = (unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 1000) as i64;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        now - up
    }
    #[cfg(not(windows))]
    {
        0
    }
}
