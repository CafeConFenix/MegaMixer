//! Icono real de cada programa (el del .exe), para que se reconozca de un vistazo.
use std::ffi::c_void;

use mega_core::png::{base64, encode_rgba};
use windows::core::HSTRING;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

use super::sessions::process_path;

/// `data:image/png;base64,...` con el icono del programa, o `None` si no se puede sacar.
pub fn for_process(pid: u32) -> Option<String> {
    let path = process_path(pid)?;
    let (w, h, rgba) = icon_rgba(&path)?;
    Some(format!("data:image/png;base64,{}", base64(&encode_rgba(w, h, &rgba))))
}

/// Lee los píxeles de un mapa de bits como BGRA de arriba abajo.
unsafe fn bits(dc: HDC, bmp: HBITMAP, w: i32, h: i32) -> Option<Vec<u8>> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // de arriba abajo
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let lines = GetDIBits(
        dc,
        bmp,
        0,
        h as u32,
        Some(buf.as_mut_ptr() as *mut c_void),
        &mut info,
        DIB_RGB_COLORS,
    );
    (lines == h).then_some(buf)
}

fn icon_rgba(path: &str) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut fi = SHFILEINFOW::default();
        let ok = SHGetFileInfoW(
            &HSTRING::from(path),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut fi as *mut SHFILEINFOW),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if ok == 0 || fi.hIcon.is_invalid() {
            return None;
        }
        let mut ii = ICONINFO::default();
        let got = GetIconInfo(fi.hIcon, &mut ii).is_ok();
        let _ = DestroyIcon(fi.hIcon);
        if !got {
            return None;
        }
        let result = (|| {
            if ii.hbmColor.is_invalid() {
                return None; // icono monocromo antiguo
            }
            let mut bm = BITMAP::default();
            let n = GetObjectW(
                HGDIOBJ(ii.hbmColor.0),
                std::mem::size_of::<BITMAP>() as i32,
                Some(&mut bm as *mut _ as *mut c_void),
            );
            if n == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 || bm.bmWidth > 256 {
                return None;
            }
            let (w, h) = (bm.bmWidth, bm.bmHeight);
            let dc = GetDC(HWND::default());
            let color = bits(dc, ii.hbmColor, w, h);
            let mask = if ii.hbmMask.is_invalid() {
                None
            } else {
                bits(dc, ii.hbmMask, w, h)
            };
            ReleaseDC(HWND::default(), dc);
            let mut px = color?;
            // Iconos antiguos sin transparencia: se usa la máscara.
            let has_alpha = px.chunks(4).any(|p| p[3] != 0);
            for (i, p) in px.chunks_mut(4).enumerate() {
                p.swap(0, 2); // BGRA → RGBA
                if !has_alpha {
                    let transparent = mask.as_ref().map(|m| m[i * 4] != 0).unwrap_or(false);
                    p[3] = if transparent { 0 } else { 255 };
                }
            }
            Some((w as u32, h as u32, px))
        })();
        let _ = DeleteObject(HGDIOBJ(ii.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(ii.hbmMask.0));
        result
    }
}
