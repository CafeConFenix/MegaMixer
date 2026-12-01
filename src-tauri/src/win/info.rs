//! Datos del sistema para el informe de diagnóstico.
use std::ffi::c_void;

use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};

const KEY: PCWSTR = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");

fn reg_string(name: PCWSTR) -> Option<String> {
    unsafe {
        let mut buf = [0u16; 256];
        let mut size = (buf.len() * 2) as u32;
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            KEY,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut size),
        )
        .ok()
        .ok()?;
        let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

fn reg_dword(name: PCWSTR) -> Option<u32> {
    unsafe {
        let mut v = 0u32;
        let mut size = 4u32;
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            KEY,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut c_void),
            Some(&mut size),
        )
        .ok()
        .ok()?;
        Some(v)
    }
}

/// Por ejemplo "Windows 11 Pro 24H2 (build 26100.2314)".
pub fn windows_version() -> String {
    let build: u32 = reg_string(w!("CurrentBuild")).and_then(|b| b.parse().ok()).unwrap_or(0);
    let mut product = reg_string(w!("ProductName")).unwrap_or_else(|| "Windows".into());
    // El registro sigue diciendo "Windows 10" en Windows 11.
    if build >= 22_000 {
        product = product.replace("Windows 10", "Windows 11");
    }
    let display = reg_string(w!("DisplayVersion")).unwrap_or_default();
    let ubr = reg_dword(w!("UBR")).unwrap_or(0);
    format!("{product} {display} (build {build}.{ubr})")
}
