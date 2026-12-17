//! Cliente de GoXLR Utility (https://github.com/GoXLR-on-Linux/goxlr-utility).
//! Se conecta a su WebSocket local, lee los volúmenes de los faders y los puede cambiar.
//! Si la Utility no está abierta, reintenta cada 5 segundos sin molestar.
use std::collections::BTreeMap;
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
                    Ok(Message::Text(t)) => handle(&t, &mut serial, &on_event),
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

fn handle(text: &str, serial: &mut Option<String>, on_event: &impl Fn(Event)) {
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
        } else {
            on_event(Event::Connected(None));
        }
        return;
    }
    if let Some(ops) = data["Patch"].as_array() {
        let mut vols = BTreeMap::new();
        for op in ops {
            let kind = op["op"].as_str().unwrap_or("");
            if kind != "replace" && kind != "add" {
                continue;
            }
            let Some(path) = op["path"].as_str() else { continue };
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
    }
}
