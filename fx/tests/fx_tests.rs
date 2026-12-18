//! Pruebas del módulo de plugins. Las que necesitan un plugin real usan el de prueba de
//! `tests/fixtures/gain-plugin` (divide el volumen entre 2); se ejecutan con `tests/run.sh`.
//! Sin la variable `MEGA_FX_TEST_PLUGIN` se saltan.
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use mega_fx::{scan, Chain, Host, LoadSpec, Slot, SlotStatus};

fn plugin_lib() -> Option<PathBuf> {
    std::env::var_os("MEGA_FX_TEST_PLUGIN").map(PathBuf::from)
}

/// Monta un paquete `.vst3` con la forma que espera Linux, dentro de una carpeta nueva.
fn bundle(tag: &str) -> Option<(PathBuf, PathBuf)> {
    let lib = plugin_lib()?;
    let root = std::env::temp_dir().join(format!("mega-fx-test-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("MegaTest.vst3").join("Contents").join("x86_64-linux");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&lib, dir.join("MegaTest.so")).unwrap();
    Some((root.clone(), root.join("MegaTest.vst3")))
}

fn load(host: &Host, id: u64, path: &Path) -> Slot {
    let l = host
        .load(
            id,
            LoadSpec {
                path: path.to_string_lossy().into_owned(),
                ..Default::default()
            },
        )
        .expect("carga el plugin");
    Slot::new(l.plugin, false)
}

fn ramp(frames: usize) -> Vec<f32> {
    (0..frames * 2).map(|i| ((i % 200) as f32 - 100.0) / 100.0).collect()
}

#[test]
fn empty_chain_is_transparent() {
    let c = Chain::new();
    let mut s = Default::default();
    let mut b = ramp(500);
    let orig = b.clone();
    c.process(&mut s, &mut b);
    assert_eq!(b, orig);
    assert!(c.is_idle() && c.is_empty());
}

#[test]
fn scan_finds_only_effects_in_extra_folder() {
    let Some((root, _)) = bundle("scan") else { return };
    let found = scan(std::slice::from_ref(&root));
    let mine: Vec<_> = found.iter().filter(|f| f.path.contains("MegaTest.vst3")).collect();
    assert_eq!(mine.len(), 1, "{found:?}");
    assert_eq!(mine[0].name, "Mega FX Test Gain");
    assert!(!mine[0].class_id.is_empty());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn plugin_processes_audio_in_chain() {
    let Some((root, path)) = bundle("proc") else { return };
    let host = Host::start();
    let chain = Chain::new();
    let mut scratch = Default::default();

    let _ = chain.set(vec![load(&host, 1, &path)]);
    assert!(!chain.is_idle());
    // Un bloque más largo que el máximo (1024 frames) para probar que se parte y se recompone.
    let mut b = ramp(3000);
    let orig = b.clone();
    chain.process(&mut scratch, &mut b);
    for (i, (o, n)) in orig.iter().zip(&b).enumerate() {
        assert!((n - o * 0.5).abs() < 1e-5, "muestra {i}: {o} -> {n}");
    }

    // Dos en serie: un cuarto.
    let _ = chain.set(vec![load(&host, 2, &path), load(&host, 3, &path)]);
    let mut b = ramp(700);
    let orig = b.clone();
    chain.process(&mut scratch, &mut b);
    for (o, n) in orig.iter().zip(&b) {
        assert!((n - o * 0.25).abs() < 1e-5);
    }
    assert_eq!(chain.statuses(), vec![SlotStatus::Ready, SlotStatus::Ready]);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn bypass_skips_the_plugin() {
    let Some((root, path)) = bundle("bypass") else { return };
    let host = Host::start();
    let chain = Chain::new();
    let mut scratch = Default::default();
    let slot = load(&host, 1, &path);
    let bypass = slot.bypass.clone();
    let _ = chain.set(vec![slot]);

    bypass.store(true, Ordering::Relaxed);
    chain.refresh();
    assert!(chain.is_idle());
    let mut b = ramp(300);
    let orig = b.clone();
    chain.process(&mut scratch, &mut b);
    assert_eq!(b, orig);

    bypass.store(false, Ordering::Relaxed);
    chain.refresh();
    chain.process(&mut scratch, &mut b);
    assert!((b[10] - orig[10] * 0.5).abs() < 1e-5);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn state_can_be_saved_and_unloaded() {
    let Some((root, path)) = bundle("state") else { return };
    let host = Host::start();
    let slot = load(&host, 7, &path);
    let state = host.save_state(7);
    assert!(state.is_some(), "guardar estado");
    // Cargar de nuevo con ese estado no debe fallar.
    let again = host
        .load(
            8,
            LoadSpec {
                path: path.to_string_lossy().into_owned(),
                state: state.unwrap(),
                ..Default::default()
            },
        )
        .expect("recarga con estado");
    assert_eq!(again.name, "Mega FX Test Gain");
    drop(slot);
    host.unload(7);
    host.unload(8);
    assert!(host.save_state(7).is_none(), "descargado");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn missing_plugin_is_an_error_not_a_crash() {
    let host = Host::start();
    let r = host.load(
        1,
        LoadSpec {
            path: "/no/existe/Nada.vst3".into(),
            ..Default::default()
        },
    );
    assert!(r.is_err());
}

#[test]
fn chain_is_shareable_between_threads() {
    let c: Arc<Chain> = Chain::new();
    let c2 = c.clone();
    std::thread::spawn(move || {
        let mut s = Default::default();
        let mut b = ramp(64);
        c2.process(&mut s, &mut b);
    })
    .join()
    .unwrap();
}

#[test]
fn removing_a_plugin_retires_it_on_the_host_thread() {
    let Some((root, path)) = bundle("retire") else { return };
    let host = Host::start();
    let chain = Chain::new();
    let mut scratch = Default::default();
    let _ = chain.set(vec![load(&host, 10, &path)]);
    let mut b = ramp(512);
    chain.process(&mut scratch, &mut b);
    // Quitar: descarga, vacía la cadena y entrega los plugins al hilo del anfitrión.
    host.unload(10);
    let old = chain.set(Vec::new());
    host.retire(old.into_iter().map(|s| s.into_plugin()).collect());
    assert!(chain.is_idle());
    // El anfitrión sigue vivo y puede cargar otro tras destruir el primero.
    let again = load(&host, 11, &path);
    let _ = chain.set(vec![again]);
    chain.process(&mut scratch, &mut b);
    let _ = std::fs::remove_dir_all(root);
}
