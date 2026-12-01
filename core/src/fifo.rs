//! Cola de muestras entre la captura y cada salida, con control de retardo.
use std::collections::VecDeque;

pub struct Fifo {
    buf: VecDeque<f32>,
    max_len: usize,
}

impl Fifo {
    /// `max_len` en muestras (no en frames). Si se supera, se tiran las más antiguas.
    pub fn new(max_len: usize) -> Self {
        Fifo {
            buf: VecDeque::with_capacity(max_len),
            max_len,
        }
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn push(&mut self, samples: &[f32]) {
        self.buf.extend(samples.iter().copied());
        if self.buf.len() > self.max_len {
            let extra = self.buf.len() - self.max_len;
            self.buf.drain(..extra);
        }
    }

    /// Rellena `out`; si no hay muestras suficientes completa con silencio.
    pub fn pop_into(&mut self, out: &mut [f32]) {
        let n = out.len().min(self.buf.len());
        for (dst, src) in out.iter_mut().zip(self.buf.drain(..n)) {
            *dst = src;
        }
        for dst in out[n..].iter_mut() {
            *dst = 0.0;
        }
    }

    /// Deja solo las `n` muestras más recientes (corrige deriva entre relojes).
    pub fn trim_to(&mut self, n: usize) {
        if self.buf.len() > n {
            let extra = self.buf.len() - n;
            self.buf.drain(..extra);
        }
    }

    /// Muestra `i` empezando por la más antigua (sin sacarla).
    pub fn get(&self, i: usize) -> Option<f32> {
        self.buf.get(i).copied()
    }

    /// Tira las `n` muestras más antiguas.
    pub fn discard(&mut self, n: usize) {
        let n = n.min(self.buf.len());
        self.buf.drain(..n);
    }
}
