//! Utilidades para la integración con GoXLR Utility (sin red; la conexión está en la app).

/// Canales de la GoXLR que Windows ve como salidas de audio.
pub const OUTPUT_CHANNELS: [&str; 5] = ["System", "Game", "Chat", "Music", "Sample"];

/// Todos los canales con volumen que expone GoXLR Utility.
pub const ALL_CHANNELS: [&str; 11] = [
    "Mic",
    "LineIn",
    "Console",
    "System",
    "Game",
    "Chat",
    "Sample",
    "Music",
    "Headphones",
    "MicMonitor",
    "LineOut",
];

pub fn vol255_to_pct(v: u8) -> u16 {
    ((v as f32) * 100.0 / 255.0).round() as u16
}

pub fn pct_to_vol255(pct: u16) -> u8 {
    ((pct.min(100) as f32) * 255.0 / 100.0).round() as u8
}

/// `/mixers/<serie>/levels/volumes/<Canal>` → (serie, canal).
pub fn parse_volume_patch(path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["", "mixers", serial, "levels", "volumes", channel] if !serial.is_empty() && !channel.is_empty() => {
            Some((serial.to_string(), channel.to_string()))
        }
        _ => None,
    }
}

/// "System (TC-HELICON GoXLR)" → Some("System").
pub fn channel_for_device(friendly_name: &str) -> Option<&'static str> {
    if !friendly_name.to_ascii_lowercase().contains("goxlr") {
        return None;
    }
    let head = friendly_name.split(" (").next()?.trim();
    OUTPUT_CHANNELS.iter().copied().find(|c| c.eq_ignore_ascii_case(head))
}
