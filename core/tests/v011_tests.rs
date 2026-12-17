//! Pruebas de la 0.1.1: curva de volumen, iconos (PNG/base64), micro (puerta) y deriva.
use mega_core::dsp::{FrameChunker, NoiseGate};
use mega_core::drift::DriftReader;
use mega_core::fifo::Fifo;
use mega_core::gain::{fader_db, fader_to_gain};
use mega_core::png::{adler32, base64, crc32, encode_rgba};

// ---------- curva ----------
#[test]
fn fader_curve_has_fixed_points() {
    assert_eq!(fader_to_gain(0), 0.0);
    assert!((fader_to_gain(100) - 1.0).abs() < 1e-6);
    assert_eq!(fader_to_gain(500), fader_to_gain(200));
}

#[test]
fn half_sounds_like_half() {
    // 50 % ≈ -10 dB (la mitad de sonoridad percibida).
    let db = fader_db(50).unwrap();
    assert!((db + 10.0).abs() < 0.3, "{db}");
}

#[test]
fn boost_reaches_plus_12_db() {
    let db = fader_db(200).unwrap();
    assert!((db - 12.0).abs() < 0.1, "{db}");
    assert!((fader_db(150).unwrap() - 6.0).abs() < 0.1);
}

#[test]
fn fader_curve_is_monotonic() {
    let mut last = -1.0;
    for p in 0..=200u16 {
        let g = fader_to_gain(p);
        assert!(g > last, "p={p}");
        last = g;
    }
    assert_eq!(fader_db(0), None);
}

// ---------- png / base64 ----------
#[test]
fn checksums_match_known_values() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
}

#[test]
fn base64_pads_correctly() {
    assert_eq!(base64(b"Man"), "TWFu");
    assert_eq!(base64(b"Ma"), "TWE=");
    assert_eq!(base64(b"M"), "TQ==");
    assert_eq!(base64(b""), "");
}

#[test]
fn png_has_valid_structure() {
    let px = vec![255u8; 4 * 4 * 4];
    let png = encode_rgba(4, 4, &px);
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[12..16], b"IHDR");
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 4);
    assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
    // CRC del IHDR
    let crc = u32::from_be_bytes(png[29..33].try_into().unwrap());
    assert_eq!(crc, crc32(&png[12..29]));
}

// ---------- puerta de ruido ----------
fn tone(n: usize, amp: f32) -> Vec<f32> {
    (0..n).map(|i| amp * ((i as f32) * 0.05).sin()).collect()
}

#[test]
fn gate_silences_quiet_noise() {
    let mut g = NoiseGate::new(48_000, 1);
    let mut quiet = tone(48_000, 0.002); // ~ -54 dBFS
    g.process(&mut quiet);
    let tail = &quiet[24_000..];
    assert!(tail.iter().all(|s| s.abs() < 0.0005));
}

#[test]
fn gate_lets_voice_through() {
    let mut g = NoiseGate::new(48_000, 1);
    let mut loud = tone(48_000, 0.3);
    let orig = loud.clone();
    g.process(&mut loud);
    let tail = 24_000..48_000;
    for i in tail {
        assert!((loud[i] - orig[i]).abs() < 1e-3);
    }
}

// ---------- troceado en bloques fijos ----------
#[test]
fn chunker_emits_fixed_frames_in_order() {
    let mut c = FrameChunker::new(4);
    let mut got: Vec<Vec<f32>> = Vec::new();
    c.push(&[1.0, 2.0, 3.0], |f| got.push(f.to_vec()));
    assert!(got.is_empty());
    c.push(&[4.0, 5.0, 6.0, 7.0, 8.0, 9.0], |f| got.push(f.to_vec()));
    assert_eq!(got, vec![vec![1.0, 2.0, 3.0, 4.0], vec![5.0, 6.0, 7.0, 8.0]]);
}

// ---------- deriva entre relojes ----------
#[test]
fn drift_reader_copies_exactly_at_target() {
    let mut f = Fifo::new(10_000);
    let input: Vec<f32> = (0..2000).map(|i| i as f32).collect();
    f.push(&input);
    let mut r = DriftReader::new(2, 2000);
    let mut out = vec![0.0; 200];
    r.read(&mut f, &mut out);
    assert_eq!(out, input[..200].to_vec());
}

#[test]
fn drift_reader_drains_faster_when_too_full() {
    let mut f = Fifo::new(100_000);
    f.push(&vec![0.5; 40_000]);
    let mut r = DriftReader::new(2, 4_000);
    let mut out = vec![0.0; 960];
    let mut produced = 0;
    let before = f.len();
    for _ in 0..20 {
        r.read(&mut f, &mut out);
        produced += out.len();
    }
    let consumed = before - f.len();
    assert!(consumed > produced, "consumed {consumed} produced {produced}");
    // Corrección suave: nunca más de un 1 %.
    assert!((consumed as f32) < produced as f32 * 1.01 + 4.0);
}

#[test]
fn drift_reader_pads_silence_on_underrun() {
    let mut f = Fifo::new(1000);
    f.push(&[1.0, 1.0, 1.0, 1.0]);
    let mut r = DriftReader::new(2, 100);
    let mut out = vec![9.0; 20];
    r.read(&mut f, &mut out);
    assert_eq!(&out[..4], &[1.0, 1.0, 1.0, 1.0]);
    assert!(out[6..].iter().all(|s| *s == 0.0));
}

#[test]
fn base64_round_trip() {
    use mega_core::png::{base64, base64_decode};
    for len in 0..40usize {
        let data: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
        assert_eq!(base64_decode(&base64(&data)).as_deref(), Some(&data[..]), "len {len}");
    }
    assert_eq!(base64_decode("no es base64!"), None);
}

#[test]
fn fx_forces_the_engine() {
    use mega_core::plan::*;
    let v = SourceView { kind: SourceKind::App, gain_pct: 100, muted: false, outputs: vec!["a".into()], fx: true };
    // Con aparcamiento pasa por el motor aunque sea una sola salida y sin boost.
    assert!(matches!(plan_source(&v, &Parking::Device("p".into()), false), Plan::Engine { .. }));
    // Sin aparcamiento no se puede silenciar el original: queda directo (y la interfaz avisa).
    assert!(matches!(plan_source(&v, &Parking::None, false), Plan::Direct { .. }));
    let no_fx = SourceView { fx: false, ..v };
    assert!(matches!(plan_source(&no_fx, &Parking::Device("p".into()), false), Plan::Direct { .. }));
}
