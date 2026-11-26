//! Dispositivos de audio (salidas y micrófonos), su volumen y su medidor.
use windows::core::{Result, HSTRING};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, EDataFlow, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};

pub use crate::model::DeviceInfo;

pub fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

pub fn list_outputs(en: &IMMDeviceEnumerator) -> Result<Vec<DeviceInfo>> {
    list(en, eRender)
}

pub fn list_inputs(en: &IMMDeviceEnumerator) -> Result<Vec<DeviceInfo>> {
    list(en, eCapture)
}

fn list(en: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<Vec<DeviceInfo>> {
    unsafe {
        let default_id = en
            .GetDefaultAudioEndpoint(flow, eConsole)
            .ok()
            .and_then(|d| device_id(&d).ok());
        let col = en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        let mut out = Vec::new();
        for i in 0..col.GetCount()? {
            let d = col.Item(i)?;
            let id = device_id(&d)?;
            let name = friendly_name(&d).unwrap_or_else(|_| id.clone());
            out.push(DeviceInfo {
                is_default: default_id.as_deref() == Some(id.as_str()),
                id,
                name,
            });
        }
        Ok(out)
    }
}

pub fn device_id(d: &IMMDevice) -> Result<String> {
    unsafe {
        let p = d.GetId()?;
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        Ok(s)
    }
}

fn friendly_name(d: &IMMDevice) -> Result<String> {
    unsafe {
        let store = d.OpenPropertyStore(STGM_READ)?;
        let value = store.GetValue(&PKEY_Device_FriendlyName)?;
        Ok(value.to_string())
    }
}

pub fn by_id(en: &IMMDeviceEnumerator, id: &str) -> Result<IMMDevice> {
    unsafe { en.GetDevice(&HSTRING::from(id)) }
}

pub fn default_input(en: &IMMDeviceEnumerator) -> Result<IMMDevice> {
    unsafe { en.GetDefaultAudioEndpoint(eCapture, eConsole) }
}

/// Volumen y medidor de un dispositivo, guardados para no reactivarlos en cada lectura.
pub struct Endpoint {
    pub volume: IAudioEndpointVolume,
    pub meter: IAudioMeterInformation,
}

impl Endpoint {
    pub fn open(d: &IMMDevice) -> Result<Endpoint> {
        unsafe {
            Ok(Endpoint {
                volume: d.Activate(CLSCTX_ALL, None)?,
                meter: d.Activate(CLSCTX_ALL, None)?,
            })
        }
    }

    pub fn get(&self) -> (u16, bool) {
        unsafe {
            let v = self.volume.GetMasterVolumeLevelScalar().unwrap_or(1.0);
            let m = self.volume.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            ((v * 100.0).round() as u16, m)
        }
    }

    pub fn set_volume(&self, pct: u16) {
        unsafe {
            let _ = self
                .volume
                .SetMasterVolumeLevelScalar(pct.min(100) as f32 / 100.0, std::ptr::null());
        }
    }

    pub fn set_mute(&self, mute: bool) {
        unsafe {
            let _ = self.volume.SetMute(mute, std::ptr::null());
        }
    }

    pub fn peak(&self) -> f32 {
        unsafe { self.meter.GetPeakValue().unwrap_or(0.0) }
    }
}
