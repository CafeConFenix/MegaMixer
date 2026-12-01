//! Sesiones de audio: cada programa que está sonando (o preparado para sonar).
use windows::core::{Interface, PWSTR};
use windows::Win32::Foundation::{CloseHandle, S_OK};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

use super::devices::{self, DeviceInfo};

pub use crate::SYSTEM_KEY;

pub struct Session {
    pub pid: u32,
    /// "app:spotify.exe" o "app:#system".
    pub key: String,
    pub name: String,
    pub volume: ISimpleAudioVolume,
    pub meter: Option<IAudioMeterInformation>,
}

impl Session {
    pub fn set(&self, volume: f32, mute: bool) {
        unsafe {
            let _ = self.volume.SetMasterVolume(volume.clamp(0.0, 1.0), std::ptr::null());
            let _ = self.volume.SetMute(mute, std::ptr::null());
        }
    }

    pub fn peak(&self) -> f32 {
        self.meter
            .as_ref()
            .map(|m| unsafe { m.GetPeakValue().unwrap_or(0.0) })
            .unwrap_or(0.0)
    }
}

/// Recorre las sesiones de todas las salidas activas. Ignora las del propio Mega Mixer.
pub fn list(en: &IMMDeviceEnumerator, outputs: &[DeviceInfo]) -> Vec<Session> {
    let own_pid = std::process::id();
    let mut out = Vec::new();
    for dev in outputs {
        let Ok(d) = devices::by_id(en, &dev.id) else { continue };
        let Ok(mgr) = (unsafe { d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) }) else {
            continue;
        };
        let Ok(list) = (unsafe { mgr.GetSessionEnumerator() }) else {
            continue;
        };
        let count = unsafe { list.GetCount() }.unwrap_or(0);
        for i in 0..count {
            let Ok(ctl) = (unsafe { list.GetSession(i) }) else {
                continue;
            };
            if unsafe { ctl.GetState() }
                .map(|s| s == AudioSessionStateExpired)
                .unwrap_or(true)
            {
                continue;
            }
            let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let pid = unsafe { ctl2.GetProcessId() }.unwrap_or(0);
            if pid == own_pid {
                continue;
            }
            let is_system = unsafe { ctl2.IsSystemSoundsSession() } == S_OK;
            let (key, name) = if is_system {
                (SYSTEM_KEY.to_string(), "System".to_string())
            } else {
                match process_exe(pid) {
                    Some(exe) => (format!("app:{}", exe.to_lowercase()), pretty_name(&exe)),
                    None => continue,
                }
            };
            let Ok(volume) = ctl2.cast::<ISimpleAudioVolume>() else {
                continue;
            };
            let meter = ctl2.cast::<IAudioMeterInformation>().ok();
            out.push(Session {
                pid,
                key,
                name,
                volume,
                meter,
            });
        }
    }
    out
}

fn process_exe(pid: u32) -> Option<String> {
    process_path(pid).and_then(|p| p.rsplit('\\').next().map(|s| s.to_string()))
}

/// Ruta completa del ejecutable de un proceso.
pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// "spotify.exe" → "Spotify".
fn pretty_name(exe: &str) -> String {
    let stem = exe
        .strip_suffix(".exe")
        .or_else(|| exe.strip_suffix(".EXE"))
        .unwrap_or(exe);
    let mut c = stem.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => exe.to_string(),
    }
}
