//! Procesado del micrófono: puerta de ruido y troceado en bloques fijos (para el
//! supresor de ruido, que trabaja con bloques de 10 ms).

/// Puerta de ruido automática: deja pasar la voz y silencia el ruido de fondo suave
/// (ventilador, teclado lejano). Umbral con histéresis para que no "tartamudee".
pub struct NoiseGate {
    channels: usize,
    env: f32,
    gain: f32,
    open: bool,
    hold_left: usize,
    env_decay: f32,
    attack: f32,
    release: f32,
    hold: usize,
}

const OPEN_DB: f32 = -45.0;
const CLOSE_DB: f32 = -50.0;

fn db_to_amp(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

impl NoiseGate {
    pub fn new(rate: u32, channels: usize) -> Self {
        let r = rate as f32;
        NoiseGate {
            channels: channels.max(1),
            env: 0.0,
            gain: 0.0,
            open: false,
            hold_left: 0,
            env_decay: (-1.0 / (0.02 * r)).exp(), // el detector baja en ~20 ms
            attack: 1.0 / (0.002 * r),            // abre en 2 ms
            release: 1.0 / (0.15 * r),            // cierra en 150 ms
            hold: (0.1 * r) as usize,             // espera 100 ms antes de cerrar
        }
    }

    /// Procesa muestras intercaladas (L R L R...).
    pub fn process(&mut self, buf: &mut [f32]) {
        let (open_a, close_a) = (db_to_amp(OPEN_DB), db_to_amp(CLOSE_DB));
        for frame in buf.chunks_mut(self.channels) {
            let p = frame.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            self.env = if p > self.env { p } else { self.env * self.env_decay };
            if self.env >= open_a {
                self.open = true;
                self.hold_left = self.hold;
            } else if self.env < close_a {
                if self.hold_left > 0 {
                    self.hold_left -= 1;
                } else {
                    self.open = false;
                }
            }
            if self.open {
                self.gain = (self.gain + self.attack).min(1.0);
            } else {
                self.gain = (self.gain - self.release).max(0.0);
            }
            for s in frame.iter_mut() {
                *s *= self.gain;
            }
        }
    }
}

/// Junta muestras sueltas y entrega bloques de tamaño fijo.
pub struct FrameChunker {
    size: usize,
    pending: Vec<f32>,
}

impl FrameChunker {
    pub fn new(size: usize) -> Self {
        FrameChunker {
            size,
            pending: Vec::with_capacity(size),
        }
    }

    pub fn push(&mut self, samples: &[f32], mut each: impl FnMut(&mut [f32])) {
        for &s in samples {
            self.pending.push(s);
            if self.pending.len() == self.size {
                each(&mut self.pending);
                self.pending.clear();
            }
        }
    }
}
