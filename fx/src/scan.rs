//! Búsqueda de efectos VST3 instalados.
use std::path::{Path, PathBuf};

use vst3_host::discovery::{list_plugin_classes, scan_standard_paths};

/// Un efecto encontrado. `class_id` identifica la clase dentro del archivo `.vst3`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FxInfo {
    pub path: String,
    pub class_id: String,
    pub name: String,
    pub vendor: String,
}

/// Carpetas estándar de Windows (y la del usuario) más las que añada el usuario.
pub fn folders(extra: &[PathBuf]) -> Vec<PathBuf> {
    let mut v = scan_standard_paths();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        v.push(Path::new(&local).join("Programs").join("Common").join("VST3"));
    }
    v.extend(extra.iter().cloned());
    v.sort();
    v.dedup();
    v
}

/// Archivos y paquetes `.vst3` dentro de `dir` (hasta 4 niveles: hay fabricantes que usan subcarpetas).
fn modules(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let is_vst3 = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("vst3"));
        if is_vst3 {
            out.push(p);
        } else if p.is_dir() && depth > 0 {
            modules(&p, depth - 1, out);
        }
    }
}

/// Lista los efectos instalados. Los instrumentos (sintetizadores) se descartan: no procesan audio.
pub fn scan(extra: &[PathBuf]) -> Vec<FxInfo> {
    let mut files = Vec::new();
    for d in folders(extra) {
        modules(&d, 4, &mut files);
    }
    files.sort();
    files.dedup();
    let mut out = Vec::new();
    for f in files {
        // Un plugin que falla al cargarse simplemente no sale en la lista.
        let Ok(found) = std::panic::catch_unwind(|| list_plugin_classes(&f)) else {
            continue;
        };
        let Ok(found) = found else { continue };
        for c in found.classes {
            if c.category != "Audio Module Class"
                || c.sub_categories.iter().any(|s| s.eq_ignore_ascii_case("Instrument"))
            {
                continue;
            }
            out.push(FxInfo {
                path: f.to_string_lossy().into_owned(),
                class_id: c.class_id,
                name: c.name,
                vendor: if c.vendor.is_empty() {
                    found.factory.vendor.clone()
                } else {
                    c.vendor
                },
            });
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}
