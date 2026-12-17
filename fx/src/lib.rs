//! Efectos VST3 para Mega Mixer.
//!
//! * [`scan`] lista los efectos instalados (sin crear ninguno, solo leyendo la fábrica).
//! * [`Chain`] es una lista de plugins que procesa audio estéreo intercalado. La usa el hilo
//!   de captura de cada ruta; no reserva memoria mientras suena.
//! * [`Host`] lleva un hilo propio ("control") donde se cargan los plugins, se abren sus
//!   ventanas y se guarda su estado: VST3 pide que todo eso ocurra en un mismo hilo, distinto
//!   del de audio.
mod chain;
mod host;
mod scan;

pub use chain::{Chain, Scratch, Slot, SlotStatus, Stats};
pub use host::{Host, HostError, LoadSpec, Loaded};
pub use scan::{scan, FxInfo};
pub use vst3_host::Plugin;

/// Frecuencia a la que trabaja todo Mega Mixer.
pub const RATE: f64 = 48_000.0;
/// Frames máximos por bloque que se le piden a un plugin.
pub const BLOCK: usize = 1024;
pub const CHANNELS: usize = 2;
