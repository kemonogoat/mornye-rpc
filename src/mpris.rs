use std::collections::HashMap;
use std::time::Duration;

use dbus::arg::{RefArg, Variant};
use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
use dbus::blocking::Connection;

pub const BUS: &str = "org.mpris.MediaPlayer2.mornye";
pub const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const TIMEOUT: Duration = Duration::from_secs(1);

pub struct State {
    pub status: String,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_path: Option<String>,
    pub length: f64,
    pub position: f64,
}

pub fn running(conn: &Connection) -> bool {
    conn.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", TIMEOUT)
        .method_call("org.freedesktop.DBus", "NameHasOwner", (BUS,))
        .map(|(b,): (bool,)| b)
        .unwrap_or(false)
}

type Meta = HashMap<String, Variant<Box<dyn RefArg>>>;

fn s(m: &Meta, k: &str) -> String {
    m.get(k).and_then(|v| v.0.as_str()).unwrap_or_default().to_string()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(x) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(x);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl State {
    pub fn read(conn: &Connection) -> Option<State> {
        let p = conn.with_proxy(BUS, PATH, TIMEOUT);
        let status: String = p.get(PLAYER, "PlaybackStatus").ok()?;
        let meta: Meta = p.get(PLAYER, "Metadata").ok()?;
        let position: i64 = p.get(PLAYER, "Position").unwrap_or(0);

        let artist = meta
            .get("xesam:artist")
            .and_then(|v| v.0.as_iter())
            .map(|it| it.filter_map(|a| a.as_str().map(str::to_string)).collect::<Vec<_>>().join(", "))
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| "Artista desconocido".into());
        let length = meta.get("mpris:length").and_then(|v| v.0.as_i64()).unwrap_or(0);
        let track_id = meta
            .get("mpris:trackid")
            .map(|v| format!("{:?}", v.0))
            .unwrap_or_default();
        let art = s(&meta, "mpris:artUrl");

        Some(State {
            status,
            track_id,
            title: s(&meta, "xesam:title"),
            artist,
            album: s(&meta, "xesam:album"),
            art_path: art.strip_prefix("file://").map(percent_decode),
            length: length as f64 / 1e6,
            position: position as f64 / 1e6,
        })
    }
}
