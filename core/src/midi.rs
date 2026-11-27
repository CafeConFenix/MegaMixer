//! Controladores MIDI genéricos: cualquier fader, potenciómetro o botón puede manejar Mega Mixer.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MidiKind {
    /// Control Change: faders y potenciómetros (y muchos botones).
    Cc,
    /// Notas: pads y botones.
    Note,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MidiEvent {
    pub kind: MidiKind,
    /// 0..=15 (en pantalla se muestra 1..=16).
    pub channel: u8,
    pub number: u8,
    /// 0..=127. Una nota soltada vale 0.
    pub value: u8,
}

/// Un control físico concreto del controlador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MidiControl {
    pub kind: MidiKind,
    pub channel: u8,
    pub number: u8,
}

impl MidiControl {
    pub fn of(ev: &MidiEvent) -> Self {
        MidiControl { kind: ev.kind, channel: ev.channel, number: ev.number }
    }

    pub fn matches(&self, ev: &MidiEvent) -> bool {
        self.kind == ev.kind && self.channel == ev.channel && self.number == ev.number
    }

    pub fn label(&self) -> String {
        let k = match self.kind {
            MidiKind::Cc => "CC",
            MidiKind::Note => "Note",
        };
        format!("{k} {} · ch {}", self.number, self.channel + 1)
    }
}

pub fn parse(bytes: &[u8]) -> Option<MidiEvent> {
    let (status, number, value) = match bytes {
        [s, n, v, ..] => (*s, *n, *v),
        _ => return None,
    };
    if number > 127 || value > 127 {
        return None;
    }
    let channel = status & 0x0F;
    match status & 0xF0 {
        0xB0 => Some(MidiEvent { kind: MidiKind::Cc, channel, number, value }),
        0x90 => Some(MidiEvent { kind: MidiKind::Note, channel, number, value }),
        0x80 => Some(MidiEvent { kind: MidiKind::Note, channel, number, value: 0 }),
        _ => None,
    }
}

/// 0..=127 → 0..=max %.
pub fn value_to_pct(value: u8, max: u16) -> u16 {
    ((value.min(127) as f32) * max as f32 / 127.0).round() as u16
}

/// Detecta el momento de pulsar un botón (no el de soltarlo ni mantenerlo).
#[derive(Debug, Default, Clone, Copy)]
pub struct ButtonEdge {
    down: bool,
}

impl ButtonEdge {
    /// Devuelve `true` solo al pasar de suelto a pulsado.
    pub fn update(&mut self, value: u8) -> bool {
        let now = value >= 64;
        let fired = now && !self.down;
        self.down = now;
        fired
    }
}
