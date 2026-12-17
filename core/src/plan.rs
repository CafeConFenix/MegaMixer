//! Decide cómo se reproduce cada fuente según sus cables, su volumen y los ajustes.
//!
//! * `Direct`: Windows manda el programa a una salida y el volumen lo pone Windows. Coste cero.
//! * `Engine`: el motor captura el audio del programa y lo copia a cada salida con ganancia
//!   (permite boost y varias salidas exactamente iguales). El original se "aparca".
//! * `Hybrid`: sin dispositivo de aparcamiento: el original suena en la primera salida y el
//!   motor copia a las demás. El boost solo se aplica en las copias.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    App,
    Mic,
}

/// Dónde se deja el audio original de un programa cuando el motor hace las copias.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parking {
    /// Sin aparcamiento: se usa el modo híbrido.
    None,
    /// Silenciar la sesión original (experimental: depende de la versión de Windows).
    MuteSession,
    /// Mandar el original a un dispositivo que no se escucha (p. ej. VB-Cable).
    Device(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourceView {
    pub kind: SourceKind,
    /// 0..=200 (más de 100 es boost).
    pub gain_pct: u16,
    pub muted: bool,
    pub outputs: Vec<String>,
    /// Tiene plugins activos (en el programa o en alguno de sus cables): obliga a pasar por el motor.
    pub fx: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    Silent,
    Direct {
        output: String,
        volume: f32,
    },
    Engine {
        outputs: Vec<String>,
        gain: f32,
        park: Parking,
    },
    Hybrid {
        primary: String,
        primary_volume: f32,
        extra: Vec<String>,
        gain: f32,
    },
}

pub fn plan_source(src: &SourceView, parking: &Parking, mic_monitor_on: bool) -> Plan {
    if src.muted || src.outputs.is_empty() {
        return Plan::Silent;
    }
    let gain = crate::gain::fader_to_gain(src.gain_pct);

    if src.kind == SourceKind::Mic {
        if !mic_monitor_on {
            return Plan::Silent;
        }
        return Plan::Engine {
            outputs: src.outputs.clone(),
            gain,
            park: Parking::None,
        };
    }

    let boosted = gain > 1.0 || src.fx;
    let single = src.outputs.len() == 1;

    if single && !boosted {
        return Plan::Direct {
            output: src.outputs[0].clone(),
            volume: gain,
        };
    }
    match parking {
        Parking::None if single => Plan::Direct {
            output: src.outputs[0].clone(),
            volume: 1.0,
        },
        Parking::None => Plan::Hybrid {
            primary: src.outputs[0].clone(),
            primary_volume: gain.min(1.0),
            extra: src.outputs[1..].to_vec(),
            gain,
        },
        p => Plan::Engine {
            outputs: src.outputs.clone(),
            gain,
            park: p.clone(),
        },
    }
}
