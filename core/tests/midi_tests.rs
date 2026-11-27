use mega_core::midi::{parse, value_to_pct, ButtonEdge, MidiControl, MidiEvent, MidiKind};

#[test]
fn parses_control_change() {
    assert_eq!(
        parse(&[0xB3, 7, 100]),
        Some(MidiEvent { kind: MidiKind::Cc, channel: 3, number: 7, value: 100 })
    );
}

#[test]
fn parses_note_on_and_off() {
    assert_eq!(
        parse(&[0x90, 60, 127]),
        Some(MidiEvent { kind: MidiKind::Note, channel: 0, number: 60, value: 127 })
    );
    // Note On con velocidad 0 equivale a Note Off.
    assert_eq!(parse(&[0x91, 60, 0]).unwrap().value, 0);
    assert_eq!(
        parse(&[0x8F, 61, 64]),
        Some(MidiEvent { kind: MidiKind::Note, channel: 15, number: 61, value: 0 })
    );
}

#[test]
fn ignores_other_and_broken_messages() {
    assert_eq!(parse(&[0xF8]), None); // reloj
    assert_eq!(parse(&[0xE0, 0, 64]), None); // pitch bend
    assert_eq!(parse(&[0xB0, 7]), None); // incompleto
    assert_eq!(parse(&[]), None);
    assert_eq!(parse(&[0xB0, 200, 10]), None); // bytes de datos > 127
}

#[test]
fn value_scales_to_percent() {
    assert_eq!(value_to_pct(0, 100), 0);
    assert_eq!(value_to_pct(127, 100), 100);
    assert_eq!(value_to_pct(64, 100), 50);
    assert_eq!(value_to_pct(127, 200), 200);
    assert_eq!(value_to_pct(200, 100), 100); // se recorta
}

#[test]
fn control_matches_same_kind_channel_and_number() {
    let c = MidiControl { kind: MidiKind::Cc, channel: 0, number: 7 };
    assert!(c.matches(&parse(&[0xB0, 7, 1]).unwrap()));
    assert!(!c.matches(&parse(&[0xB1, 7, 1]).unwrap()));
    assert!(!c.matches(&parse(&[0xB0, 8, 1]).unwrap()));
    assert!(!c.matches(&parse(&[0x90, 7, 1]).unwrap()));
    assert_eq!(MidiControl::of(&parse(&[0xB2, 9, 5]).unwrap()), MidiControl { kind: MidiKind::Cc, channel: 2, number: 9 });
}

#[test]
fn button_fires_once_per_press() {
    let mut b = ButtonEdge::default();
    assert!(b.update(127)); // pulsado
    assert!(!b.update(127)); // sigue pulsado
    assert!(!b.update(0)); // soltado
    assert!(b.update(100)); // otra pulsación
}

#[test]
fn control_has_readable_label() {
    assert_eq!(MidiControl { kind: MidiKind::Cc, channel: 0, number: 7 }.label(), "CC 7 · ch 1");
    assert_eq!(MidiControl { kind: MidiKind::Note, channel: 9, number: 36 }.label(), "Note 36 · ch 10");
}
