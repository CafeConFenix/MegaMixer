//! Cliente de GoXLR Utility (https://github.com/GoXLR-on-Linux/goxlr-utility).
//! Se conecta a su WebSocket local, lee los volúmenes de los faders y los puede cambiar.
//! Si la Utility no está abierta, reintenta cada 5 segundos sin molestar.
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use mega_core::goxlr::parse_volume_patch;
use serde_json::{json, Value};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{connect, Message};

const URL: &str = "ws://localhost:14564/api/websocket";

pub enum Cmd {
    SetVolume(String, u8),
    Stop,
}

pub enum Event {
    Connected(Option<String>),
    Disconnected,
    /// Volúmenes 0..=255 por canal (todos o solo los que han cambiado).
    Volumes(BTreeMap<String, u8>),
    /// Canales silenciados en la mesa (botón del fader).
    Muted(BTreeSet<String>),
}

pub fn spawn(on_event: impl Fn(Event) + Send + 'static) -> Sender<Cmd> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("mega-goxlr".into())
        .spawn(move || run(rx, on_event))
        .expect("hilo goxlr");
    tx
}

fn run(rx: Receiver<Cmd>, on_event: impl Fn(Event)) {
    loop {
        if let Ok((mut ws, _)) = connect(URL) {
            if let MaybeTlsStream::Plain(s) = ws.get_mut() {
                let _ = s.set_read_timeout(Some(Duration::from_millis(100)));
            }
            let _ = ws.send(Message::Text(json!({"id": 0, "data": "GetStatus"}).to_string()));
            let mut serial: Option<String> = None;
            let mut faders: BTreeMap<String, (String, String)> = BTreeMap::new();
            let mut next_id: u64 = 1;
            'conn: loop {
                loop {
                    match rx.try_recv() {
                        Ok(Cmd::SetVolume(ch, v)) => {
                            if let Some(s) = &serial {
                                let msg = json!({"id": next_id, "data": {"Command": [s, {"SetVolume": [ch, v]}]}});
                                next_id += 1;
                                if ws.send(Message::Text(msg.to_string())).is_err() {
                                    break 'conn;
                                }
                            }
                        }
                        Ok(Cmd::Stop) | Err(TryRecvError::Disconnected) => return,
                        Err(TryRecvError::Empty) => break,
                    }
                }
                match ws.read() {
                    Ok(Message::Text(t)) => handle(&t, &mut serial, &mut faders, &on_event),
                    Ok(Message::Close(_)) => break,
                    Ok(_) => {}
                    Err(tungstenite::Error::Io(e))
                        if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                    Err(_) => break,
                }
            }
            on_event(Event::Disconnected);
        }
        // Espera 5 s antes de reintentar, dormido del todo (despierta solo para parar).
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match rx.recv_timeout(left) {
                Ok(Cmd::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => break,
            }
        }
    }
}

/// Canales cuyo fader está silenciado (cualquier estado distinto de "Unmuted").
fn muted_channels(faders: &BTreeMap<String, (String, String)>) -> BTreeSet<String> {
    faders
        .values()
        .filter(|(_, state)| state != "Unmuted" && !state.is_empty())
        .map(|(ch, _)| ch.clone())
        .collect()
}

fn handle(
    text: &str,
    serial: &mut Option<String>,
    faders: &mut BTreeMap<String, (String, String)>,
    on_event: &impl Fn(Event),
) {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let data = &v["data"];
    if let Some(mixers) = data["Status"]["mixers"].as_object() {
        if let Some((s, mixer)) = mixers.iter().next() {
            *serial = Some(s.clone());
            on_event(Event::Connected(Some(s.clone())));
            let mut vols = BTreeMap::new();
            if let Some(map) = mixer["levels"]["volumes"].as_object() {
                for (ch, val) in map {
                    if let Some(n) = val.as_u64() {
                        vols.insert(ch.clone(), n.min(255) as u8);
                    }
                }
            }
            on_event(Event::Volumes(vols));
            faders.clear();
            if let Some(map) = mixer["fader_status"].as_object() {
                for (f, st) in map {
                    let ch = st["channel"].as_str().unwrap_or("").to_string();
                    let state = st["mute_state"].as_str().unwrap_or("").to_string();
                    faders.insert(f.clone(), (ch, state));
                }
            }
            on_event(Event::Muted(muted_channels(faders)));
        } else {
            on_event(Event::Connected(None));
        }
        return;
    }
    if let Some(ops) = data["Patch"].as_array() {
        let mut vols = BTreeMap::new();
        let mut faders_changed = false;
        for op in ops {
            let kind = op["op"].as_str().unwrap_or("");
            if kind != "replace" && kind != "add" {
                continue;
            }
            let Some(path) = op["path"].as_str() else { continue };
            let parts: Vec<&str> = path.split('/').collect();
            if let ["", "mixers", s, "fader_status", fader, field] = parts.as_slice() {
                if serial.as_deref() == Some(*s) {
                    if let Some(val) = op["value"].as_str() {
                        let e = faders.entry(fader.to_string()).or_default();
                        match *field {
                            "channel" => e.0 = val.to_string(),
                            "mute_state" => e.1 = val.to_string(),
                            _ => continue,
                        }
                        faders_changed = true;
                    }
                }
                continue;
            }
            if let Some((s, ch)) = parse_volume_patch(path) {
                if serial.as_deref() == Some(s.as_str()) {
                    if let Some(n) = op["value"].as_u64() {
                        vols.insert(ch, n.min(255) as u8);
                    }
                }
            }
        }
        if !vols.is_empty() {
            on_event(Event::Volumes(vols));
        }
        if faders_changed {
            on_event(Event::Muted(muted_channels(faders)));
        }
    }
}
