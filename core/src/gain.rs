//! Ganancia, boost y limitador suave para que el boost no distorsione.

pub const MAX_FADER: u16 = 200;
const KNEE: f32 = 0.8;
/// Techo de salida: deja margen para que nunca haya clipping.
const CEIL: f32 = 0.98;

/// Posición del fader (0..=200 %) a ganancia lineal (0.0..=2.0).
pub fn fader_to_gain(pct: u16) -> f32 {
    pct.min(MAX_FADER) as f32 / 100.0
}

/// Transparente hasta 0.8; por encima comprime suavemente y nunca pasa de 0.98.
#[inline]
pub fn soft_limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        let y = KNEE + (CEIL - KNEE) * ((a - KNEE) / (CEIL - KNEE)).tanh();
        y.copysign(x)
    }
}

pub fn apply_gain(buf: &mut [f32], gain: f32) {
    if gain == 1.0 {
        for s in buf.iter_mut() {
            *s = soft_limit(*s);
        }
        return;
    }
    for s in buf.iter_mut() {
        *s = soft_limit(*s * gain);
    }
}

pub fn peak(buf: &[f32]) -> f32 {
    buf.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}
