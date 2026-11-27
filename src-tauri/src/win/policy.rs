//! Salida por programa: la misma función que usa Windows en
//! Configuración → Sonido → Mezclador de volumen ("Dispositivo de salida" por aplicación).
//!
//! Windows no la documenta públicamente; se accede a la fábrica interna `AudioPolicyConfig`
//! (Windows 10 1803 en adelante y Windows 11). Es lo mismo que hacen EarTrumpet o SoundSwitch.
use std::ffi::c_void;
use std::mem::{transmute, transmute_copy};
use windows::core::{IUnknown, Interface, Result, GUID, HRESULT, HSTRING};
use windows::Win32::Media::Audio::{eConsole, eMultimedia, eRender};
use windows::Win32::System::WinRT::RoGetActivationFactory;

const CLASS: &str = "Windows.Media.Internal.AudioPolicyConfig";
/// Windows 10 21H2 en adelante y Windows 11.
const IID_FACTORY_21H2: GUID = GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324);
/// Windows 10 1803 a 21H1 (misma disposición de métodos, otro identificador).
const IID_FACTORY_1803: GUID = GUID::from_u128(0x2a59116d_6c4f_45e0_a74f_707e3fef9258);
// Posiciones en la vtable (IUnknown 3 + IInspectable 3 + 19 métodos previos).
const SLOT_SET: usize = 25;
const SLOT_GET: usize = 26;
const SLOT_CLEAR_ALL: usize = 27;
const SLOT_RELEASE: usize = 2;
const RENDER_SUFFIX: &str = "#{e6327cad-dcec-4949-ae8a-991e976a79d2}";
const PREFIX: &str = r"\\?\SWD#MMDEVAPI#";

type SetFn = unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut c_void) -> HRESULT;
type GetFn = unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut *mut c_void) -> HRESULT;
type ClearFn = unsafe extern "system" fn(*mut c_void) -> HRESULT;
type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;

pub struct PolicyConfig {
    ptr: *mut c_void,
}

// Solo se usa desde el hilo del motor (COM multihilo).
unsafe impl Send for PolicyConfig {}

impl PolicyConfig {
    pub fn new() -> Result<Self> {
        unsafe {
            let unk: IUnknown = RoGetActivationFactory(&HSTRING::from(CLASS))?;
            let mut ptr = std::ptr::null_mut();
            if unk.query(&IID_FACTORY_21H2, &mut ptr).is_err() || ptr.is_null() {
                unk.query(&IID_FACTORY_1803, &mut ptr).ok()?;
            }
            Ok(PolicyConfig { ptr })
        }
    }

    unsafe fn slot(&self, i: usize) -> usize {
        let vtable = *(self.ptr as *const *const usize);
        *vtable.add(i)
    }

    /// `None` devuelve el programa a la salida predeterminada de Windows.
    pub fn set_app_output(&self, pid: u32, device_id: Option<&str>) -> Result<()> {
        let hs = match device_id {
            Some(id) => HSTRING::from(format!("{PREFIX}{id}{RENDER_SUFFIX}")),
            None => HSTRING::new(),
        };
        unsafe {
            let f: SetFn = transmute(self.slot(SLOT_SET));
            let raw: *mut c_void = transmute_copy(&hs);
            for role in [eConsole.0, eMultimedia.0] {
                f(self.ptr, pid, eRender.0, role, raw).ok()?;
            }
        }
        Ok(())
    }

    /// Borra todas las salidas por programa guardadas en Windows (botón "Restablecer").
    pub fn clear_all(&self) -> Result<()> {
        unsafe {
            let f: ClearFn = transmute(self.slot(SLOT_CLEAR_ALL));
            f(self.ptr).ok()
        }
    }

    #[allow(dead_code)]
    pub fn get_app_output(&self, pid: u32) -> Option<String> {
        unsafe {
            let f: GetFn = transmute(self.slot(SLOT_GET));
            let mut raw: *mut c_void = std::ptr::null_mut();
            f(self.ptr, pid, eRender.0, eMultimedia.0, &mut raw).ok().ok()?;
            if raw.is_null() {
                return None;
            }
            let hs: HSTRING = transmute(raw); // toma posesión y lo libera al salir
            parse_device_path(&hs.to_string())
        }
    }
}

impl Drop for PolicyConfig {
    fn drop(&mut self) {
        unsafe {
            let f: ReleaseFn = transmute(self.slot(SLOT_RELEASE));
            f(self.ptr);
        }
    }
}

fn parse_device_path(path: &str) -> Option<String> {
    let rest = path.strip_prefix(PREFIX)?;
    let end = rest.find("#{")?;
    Some(rest[..end].to_string())
}
