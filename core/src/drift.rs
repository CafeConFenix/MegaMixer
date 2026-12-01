//! Compensa la diferencia de reloj entre tarjetas de sonido.
//!
//! Cada dispositivo tiene su propio reloj: 48 000 Hz en uno pueden ser 48 003 en otro. Al
//! copiar audio durante horas, la cola entre captura y salida crece o se vacía y acaban
//! saliendo chasquidos. En vez de tirar trozos, la salida lee un pelín más deprisa o más
//! despacio (como mucho un 0,5 %, inaudible) para mantener la cola en su punto.
use crate::fifo::Fifo;

const MAX_DEV: f64 = 0.005;
/// Por debajo de este error relativo no se corrige (evita que el ritmo "baile").
const DEADBAND: f64 = 0.25;
const SMOOTH: f64 = 0.05;

pub struct DriftReader {
    channels: usize,
    target_frames: f64,
    ratio: f64,
    frac: f64,
}

impl DriftReader {
    /// `target` en muestras (frames × canales).
    pub fn new(channels: usize, target: usize) -> Self {
        DriftReader {
            channels: channels.max(1),
            target_frames: (target / channels.max(1)).max(1) as f64,
            ratio: 1.0,
            frac: 0.0,
        }
    }

    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    /// Rellena `out` desde la cola; si falta audio, completa con silencio.
    pub fn read(&mut self, fifo: &mut Fifo, out: &mut [f32]) {
        let ch = self.channels;
        let avail = fifo.len() / ch;
        let err = (avail as f64 - self.target_frames) / self.target_frames;
        let want = if err.abs() < DEADBAND { 1.0 } else { 1.0 + (err * 0.002).clamp(-MAX_DEV, MAX_DEV) };
        self.ratio += (want - self.ratio) * SMOOTH;
        if (self.ratio - 1.0).abs() < 1e-7 {
            self.ratio = 1.0;
        }

        let frames = out.len() / ch;
        let mut used = 0usize;
        for j in 0..frames {
            let pos = self.frac + j as f64 * self.ratio;
            let i = pos.floor() as usize;
            let t = (pos - i as f64) as f32;
            for c in 0..ch {
                let a = if i < avail { fifo.get(i * ch + c) } else { None };
                let v = match a {
                    None => 0.0,
                    Some(a) if t == 0.0 => a,
                    Some(a) => {
                        let b = if i + 1 < avail { fifo.get((i + 1) * ch + c).unwrap_or(a) } else { a };
                        a + (b - a) * t
                    }
                };
                out[j * ch + c] = v;
            }
            if i < avail {
                used = i + 1;
            }
        }
        let end = self.frac + frames as f64 * self.ratio;
        let whole = end.floor() as usize;
        if whole <= avail {
            fifo.discard(whole * ch);
            self.frac = end - whole as f64;
        } else {
            fifo.discard(used.max(avail) * ch);
            self.frac = 0.0;
        }
    }
}
