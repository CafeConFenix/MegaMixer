//! Ganancia, boost y limitador suave para que el boost no distorsione.

pub const MAX_FADER: u16 = 200;
const KNEE: f32 = 0.8;
/// Techo de salida: deja margen para que nunca haya clipping.
const CEIL: f32 = 0.98;

/// Exponente de la curva: con él, 50 % ≈ -10 dB, que el oído percibe como "la mitad".
const TAPER: f32 = 1.661;
/// Boost máximo al 200 %: +12 dB (el limitador evita la distorsión).
const BOOST_DB: f32 = 12.0;

/// Posición del fader (0..=200 %) a ganancia lineal.
///
/// Hasta 100 % sigue una curva de sonoridad (como un fader de mesa de mezclas, pero en %),
/// para que la parte baja del fader sea útil. De 100 a 200 % sube en dB hasta +12 dB.
pub fn fader_to_gain(pct: u16) -> f32 {
    let p = pct.min(MAX_FADER) as f32 / 100.0;
    if p <= 1.0 {
        p.powf(TAPER)
    } else {
        10f32.powf((p - 1.0) * BOOST_DB / 20.0)
    }
}

/// La misma posición en decibelios (para mostrarla); `None` = silencio.
pub fn fader_db(pct: u16) -> Option<f32> {
    let g = fader_to_gain(pct);
    (g > 0.0).then(|| 20.0 * g.log10())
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
