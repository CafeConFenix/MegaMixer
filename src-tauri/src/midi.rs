//! Controladores MIDI (cualquier marca): faders, potenciómetros y botones.
//!
//! En Windows un puerto MIDI de entrada solo lo puede abrir un programa a la vez, así que
//! Mega Mixer solo abre los controladores cuando hace falta (hay asignaciones o se está
//! aprendiendo un control). Así no se los quita a tu DAW u otros programas si no los usas aquí.
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

use mega_core::midi::{parse, MidiEvent};
use midir::{Ignore, MidiInput, MidiInputConnection};

const CLIENT: &str = "Mega Mixer";
const SCAN_EVERY: Duration = Duration::from_secs(1);

pub enum Cmd {
    Stop,
}

pub enum Event {
    /// Nombres de los controladores conectados (ordenados).
    Ports(Vec<String>),
    Message(MidiEvent),
}

pub type Handler = Arc<dyn Fn(Event) + Send + Sync>;

/// `wanted` indica si hay que tener abiertos los controladores.
pub fn spawn(wanted: Arc<AtomicBool>, on_event: Handler) -> Sender<Cmd> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("mega-midi".into())
        .spawn(move || run(rx, wanted, on_event))
        .expect("hilo midi");
    tx
}

fn port_names() -> Vec<String> {
    let Ok(mi) = MidiInput::new(CLIENT) else {
        return Vec::new();
    };
    let mut names: Vec<String> = mi.ports().iter().filter_map(|p| mi.port_name(p).ok()).collect();
    names.sort();
    names.dedup();
    names
}

fn open(name: &str, on_event: &Handler) -> Option<MidiInputConnection<()>> {
    let mut input = MidiInput::new(CLIENT).ok()?;
    input.ignore(Ignore::All);
    let port = input
        .ports()
        .into_iter()
        .find(|p| input.port_name(p).ok().as_deref() == Some(name))?;
    let cb = on_event.clone();
    match input.connect(
        &port,
        "mega-mixer-in",
        move |_stamp, bytes, _| {
            if let Some(ev) = parse(bytes) {
                cb(Event::Message(ev));
            }
        },
        (),
    ) {
        Ok(c) => Some(c),
        Err(e) => {
            crate::log(&format!("MIDI {name}: {e}"));
            None
        }
    }
}

fn run(rx: Receiver<Cmd>, wanted: Arc<AtomicBool>, on_event: Handler) {
    let mut conns: HashMap<String, MidiInputConnection<()>> = HashMap::new();
    let mut last: Option<Vec<String>> = None;
    loop {
        let names = port_names();
        if wanted.load(Ordering::Relaxed) {
            conns.retain(|n, _| names.contains(n));
            for n in &names {
                if !conns.contains_key(n) {
                    if let Some(c) = open(n, &on_event) {
                        conns.insert(n.clone(), c);
                    }
                }
            }
        } else {
            conns.clear(); // los suelta para otros programas
        }
        if last.as_ref() != Some(&names) {
            on_event(Event::Ports(names.clone()));
            last = Some(names);
        }
        match rx.recv_timeout(SCAN_EVERY) {
            Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}
