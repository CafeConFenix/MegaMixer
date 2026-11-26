use mega_core::fifo::Fifo;
use mega_core::gain::{fader_to_gain, soft_limit, apply_gain, peak};
use mega_core::goxlr::{channel_for_device, parse_volume_patch, pct_to_vol255, vol255_to_pct};
use mega_core::patchbay::{LinkError, PatchBay, MAX_OUTPUTS_PER_SOURCE};
use mega_core::plan::{plan_source, Parking, Plan, SourceKind, SourceView};

// ---------- patch bay ----------
#[test]
fn connect_and_disconnect() {
    let mut pb = PatchBay::default();
    pb.connect("app:spotify.exe", "dev-a").unwrap();
    assert!(pb.is_linked("app:spotify.exe", "dev-a"));
    assert!(pb.disconnect("app:spotify.exe", "dev-a"));
    assert!(!pb.is_linked("app:spotify.exe", "dev-a"));
    assert!(!pb.disconnect("app:spotify.exe", "dev-a"));
}

#[test]
fn duplicate_link_is_rejected() {
    let mut pb = PatchBay::default();
    pb.connect("s", "a").unwrap();
    assert_eq!(pb.connect("s", "a"), Err(LinkError::AlreadyLinked));
    assert_eq!(pb.outputs_of("s"), vec!["a".to_string()]);
}

#[test]
fn at_most_three_outputs_per_source() {
    assert_eq!(MAX_OUTPUTS_PER_SOURCE, 3);
    let mut pb = PatchBay::default();
    for o in ["a", "b", "c"] { pb.connect("s", o).unwrap(); }
    assert_eq!(pb.connect("s", "d"), Err(LinkError::TooManyOutputs));
    // other sources are unaffected
    pb.connect("t", "d").unwrap();
}

#[test]
fn removing_an_output_drops_its_cables() {
    let mut pb = PatchBay::default();
    pb.connect("s", "a").unwrap();
    pb.connect("t", "a").unwrap();
    pb.connect("t", "b").unwrap();
    let removed = pb.remove_output("a");
    assert_eq!(removed.len(), 2);
    assert_eq!(pb.outputs_of("t"), vec!["b".to_string()]);
}

#[test]
fn outputs_keep_insertion_order() {
    let mut pb = PatchBay::default();
    pb.connect("s", "b").unwrap();
    pb.connect("s", "a").unwrap();
    assert_eq!(pb.outputs_of("s"), vec!["b".to_string(), "a".to_string()]);
}

// ---------- plan ----------
fn app(outputs: &[&str], gain: u16) -> SourceView {
    SourceView { kind: SourceKind::App, gain_pct: gain, muted: false, outputs: outputs.iter().map(|s| s.to_string()).collect() }
}

#[test]
fn no_cables_means_silent() {
    assert_eq!(plan_source(&app(&[], 100), &Parking::None, true), Plan::Silent);
}

#[test]
fn muted_app_is_silent() {
    let mut s = app(&["a"], 80);
    s.muted = true;
    assert_eq!(plan_source(&s, &Parking::None, true), Plan::Silent);
}

#[test]
fn single_output_without_boost_is_direct() {
    assert_eq!(
        plan_source(&app(&["a"], 70), &Parking::None, true),
        Plan::Direct { output: "a".into(), volume: 0.70 }
    );
}

#[test]
fn boost_with_parking_device_uses_engine() {
    let p = Parking::Device("park".into());
    assert_eq!(
        plan_source(&app(&["a"], 150), &p, true),
        Plan::Engine { outputs: vec!["a".into()], gain: 1.5, park: p.clone() }
    );
}

#[test]
fn several_outputs_with_parking_use_engine_for_all() {
    let p = Parking::MuteSession;
    assert_eq!(
        plan_source(&app(&["a", "b"], 100), &p, true),
        Plan::Engine { outputs: vec!["a".into(), "b".into()], gain: 1.0, park: p.clone() }
    );
}

#[test]
fn several_outputs_without_parking_is_hybrid_and_caps_primary() {
    assert_eq!(
        plan_source(&app(&["a", "b", "c"], 150), &Parking::None, true),
        Plan::Hybrid { primary: "a".into(), primary_volume: 1.0, extra: vec!["b".into(), "c".into()], gain: 1.5 }
    );
}

#[test]
fn boost_without_parking_on_single_output_is_capped_direct() {
    // Without a parking device boost cannot be applied cleanly: stay direct at 100 %.
    assert_eq!(
        plan_source(&app(&["a"], 180), &Parking::None, true),
        Plan::Direct { output: "a".into(), volume: 1.0 }
    );
}

#[test]
fn mic_follows_monitor_switch() {
    let mic = SourceView { kind: SourceKind::Mic, gain_pct: 120, muted: false, outputs: vec!["a".into()] };
    assert_eq!(plan_source(&mic, &Parking::None, false), Plan::Silent);
    assert_eq!(
        plan_source(&mic, &Parking::None, true),
        Plan::Engine { outputs: vec!["a".into()], gain: 1.2, park: Parking::None }
    );
}

// ---------- gain ----------
#[test]
fn fader_maps_linearly_and_clamps() {
    assert_eq!(fader_to_gain(0), 0.0);
    assert_eq!(fader_to_gain(100), 1.0);
    assert_eq!(fader_to_gain(200), 2.0);
    assert_eq!(fader_to_gain(500), 2.0);
}

#[test]
fn limiter_is_transparent_below_knee_and_bounded_above() {
    assert_eq!(soft_limit(0.5), 0.5);
    assert_eq!(soft_limit(-0.5), -0.5);
    for x in [0.9f32, 1.5, 3.0, 10.0] {
        let y = soft_limit(x);
        assert!(y < 1.0 && y > 0.8, "x={x} y={y}");
        assert_eq!(soft_limit(-x), -y);
    }
    // monotonic
    assert!(soft_limit(2.0) > soft_limit(1.5));
}

#[test]
fn apply_gain_boosts_and_never_clips() {
    let mut buf = vec![0.1, -0.2, 0.7, -0.9];
    apply_gain(&mut buf, 2.0);
    assert!((buf[0] - 0.2).abs() < 1e-6);
    assert!((buf[1] + 0.4).abs() < 1e-6);
    assert!(buf.iter().all(|s| s.abs() < 1.0));
    assert!(peak(&buf) > 0.8);
}

// ---------- fifo ----------
#[test]
fn fifo_pads_with_silence_on_underrun() {
    let mut f = Fifo::new(48_000);
    f.push(&[1.0, 2.0]);
    let mut out = [9.0f32; 4];
    f.pop_into(&mut out);
    assert_eq!(out, [1.0, 2.0, 0.0, 0.0]);
}

#[test]
fn fifo_drops_oldest_when_latency_grows() {
    let mut f = Fifo::new(10);
    f.push(&(0..25).map(|x| x as f32).collect::<Vec<_>>());
    assert!(f.len() <= 10);
    let mut out = [0.0f32; 1];
    f.pop_into(&mut out);
    assert_eq!(out[0], 15.0); // oldest samples were dropped
}

#[test]
fn fifo_trim_keeps_newest() {
    let mut f = Fifo::new(100);
    f.push(&(0..50).map(|x| x as f32).collect::<Vec<_>>());
    f.trim_to(10);
    assert_eq!(f.len(), 10);
    let mut out = [0.0f32; 1];
    f.pop_into(&mut out);
    assert_eq!(out[0], 40.0);
}

// ---------- goxlr ----------
#[test]
fn goxlr_volume_conversions_roundtrip() {
    assert_eq!(vol255_to_pct(0), 0);
    assert_eq!(vol255_to_pct(255), 100);
    assert_eq!(pct_to_vol255(100), 255);
    assert_eq!(pct_to_vol255(0), 0);
    assert_eq!(pct_to_vol255(150), 255);
    for p in 0..=100u16 { assert_eq!(vol255_to_pct(pct_to_vol255(p)), p); }
}

#[test]
fn goxlr_patch_path_parsing() {
    assert_eq!(
        parse_volume_patch("/mixers/S210401234567/levels/volumes/System"),
        Some(("S210401234567".to_string(), "System".to_string()))
    );
    assert_eq!(parse_volume_patch("/mixers/S1/levels/bleep"), None);
    assert_eq!(parse_volume_patch("/config/x"), None);
}

#[test]
fn goxlr_device_names_map_to_channels() {
    assert_eq!(channel_for_device("System (TC-HELICON GoXLR)"), Some("System"));
    assert_eq!(channel_for_device("Game (TC-Helicon GoXLR)"), Some("Game"));
    assert_eq!(channel_for_device("Chat (TC-HELICON GoXLRMini)"), Some("Chat"));
    assert_eq!(channel_for_device("Music (TC-HELICON GoXLR)"), Some("Music"));
    assert_eq!(channel_for_device("Altavoces (Realtek(R) Audio)"), None);
    assert_eq!(channel_for_device("Broadcast Stream Mix (TC-HELICON GoXLR)"), None);
}
