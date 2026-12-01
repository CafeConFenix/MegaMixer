//! Todo lo que habla con el audio de Windows (WASAPI y la política de audio por programa).
pub mod devices;
pub mod icons;
pub mod info;
pub mod policy;
pub mod sessions;
pub mod stream;

use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

/// Inicializa COM en el hilo actual y lo libera al salir del ámbito.
pub struct ComGuard;

impl ComGuard {
    pub fn init() -> ComGuard {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        ComGuard
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
