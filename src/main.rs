//! Discord Rich Presence para Mornye.
//!
//! Event-driven: mientras Mornye no está abierto el proceso duerme bloqueado en D-Bus
//! (0 % CPU). Solo se conecta a Discord cuando Mornye y Discord están abiertos a la vez,
//! y borra la presencia si desactivas "Compartir actividad" en Discord.

mod cover;
mod discord;
mod mpris;
mod quality;
mod settings;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dbus::blocking::Connection;
use dbus::message::MatchRule;
use serde_json::{json, Value};

/// App de Discord que trae Mornye (nombre "Mornye" + su icono).
pub const CLIENT_ID: &str = "1549854098801692862";
pub const LOGO_URL: &str =
    "https://cdn.discordapp.com/app-icons/1549854098801692862/9aba64c00895da636969167e5e3af668.png?size=256";

const TICK: Duration = Duration::from_secs(5);
const DISCORD_RETRY: Duration = Duration::from_secs(10);
const IDLE: Duration = Duration::from_secs(3600);
const MIN_GAP: Duration = Duration::from_secs(4); // Discord admite ~5 updates/20 s

#[macro_export]
macro_rules! log {
    ($($t:tt)*) => { eprintln!($($t)*) };
}

pub fn home() -> String {
    std::env::var("HOME").unwrap_or_else(|_| ".".into())
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64()
}

fn clip(s: &str, n: usize) -> String {
    let s = if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n - 1).chain(std::iter::once('…')).collect()
    };
    if s.chars().count() < 2 {
        format!("{s}  ") // Discord exige mínimo 2 caracteres
    } else {
        s
    }
}

fn build(st: &mpris::State) -> Value {
    let q = quality::lookup(&st.title, &st.artist, &st.album, st.art_path.as_deref());
    let playing = st.status == "Playing";
    let state = match &q {
        Some(q) => format!("{} · {}", st.artist, q),
        None => st.artist.clone(),
    };
    let details = if playing { st.title.clone() } else { format!("⏸ {}", st.title) };
    let album = if st.album.is_empty() { &st.title } else { &st.album };

    let mut assets = json!({
        "large_text": clip(album, 128),
        "small_text": if playing { "Mornye" } else { "Mornye · En pausa" },
    });
    match cover::url(&st.title, &st.artist, &st.album) {
        Some(url) => {
            assets["large_image"] = url.into();
            assets["small_image"] = LOGO_URL.into();
        }
        None => assets["large_image"] = LOGO_URL.into(),
    }

    let mut act = json!({
        "type": 2,                // Listening
        "status_display_type": 2, // lista de miembros: "Escuchando <canción>"
        "details": clip(&details, 128),
        "state": clip(&state, 128),
        "assets": assets,
    });
    if playing && st.length > 0.0 {
        let start = now() - st.position;
        act["timestamps"] = json!({
            "start": (start * 1000.0) as i64,
            "end": ((start + st.length) * 1000.0) as i64,
        });
    }
    act
}

struct Account {
    client: discord::Client,
    path: String,
    visibility: settings::Watcher,
    shown: bool,
}

impl Account {
    fn name(&self) -> String {
        self.client.user_id.clone().unwrap_or_else(|| self.path.clone())
    }
}

fn main() {
    let conn = Connection::new_session().expect("no hay bus de sesión D-Bus");

    // Señales: aparición/cierre de Mornye y cambios del reproductor.
    let owner_changed = Arc::new(AtomicBool::new(true));
    let dirty = Arc::new(AtomicBool::new(true));
    {
        let f = owner_changed.clone();
        conn.add_match(
            MatchRule::new_signal("org.freedesktop.DBus", "NameOwnerChanged"),
            move |(name, _, _): (String, String, String), _, _| {
                if name == mpris::BUS {
                    f.store(true, Ordering::Relaxed);
                }
                true
            },
        )
        .expect("add_match NameOwnerChanged");
    }
    for (iface, member) in [
        ("org.freedesktop.DBus.Properties", "PropertiesChanged"),
        ("org.mpris.MediaPlayer2.Player", "Seeked"),
    ] {
        let d = dirty.clone();
        conn.add_match(
            MatchRule::new_signal(iface, member).with_path(mpris::PATH),
            move |_: (), _, _| {
                d.store(true, Ordering::Relaxed);
                true
            },
        )
        .expect("add_match player");
    }

    let mut mornye_up = false;
    let mut accounts: Vec<Account> = Vec::new();
    let mut last_scan: Option<Instant> = None;
    let mut last_key: Option<(String, String)> = None;
    let mut last_anchor = 0.0;
    let mut last_sent: Option<Instant> = None;

    loop {
        let timeout = if mornye_up { TICK } else { IDLE };
        if let Err(e) = conn.process(timeout) {
            log!("D-Bus: {e}");
            std::thread::sleep(TICK);
        }

        if owner_changed.swap(false, Ordering::Relaxed) {
            let up = mpris::running(&conn);
            if up != mornye_up {
                log!("Mornye {}", if up { "abierto" } else { "cerrado" });
            }
            mornye_up = up;
        }
        dirty.store(false, Ordering::Relaxed);

        if !mornye_up {
            for mut a in accounts.drain(..) {
                a.client.clear();
                log!("Desconectado de {} (Mornye cerrado)", a.name());
            }
            last_key = None;
            last_scan = None;
            continue;
        }

        // Cuentas de Discord: quitar las cerradas y buscar nuevas (una por socket IPC).
        accounts.retain_mut(|a| {
            let ok = a.client.alive();
            if !ok {
                log!("Discord cerrado ({})", a.name());
            }
            ok
        });
        if last_scan.is_none_or(|t| t.elapsed() >= DISCORD_RETRY) {
            last_scan = Some(Instant::now());
            for path in discord::socket_paths() {
                if accounts.iter().any(|a| a.path == path) {
                    continue;
                }
                if let Some(c) = discord::Client::connect(&path, CLIENT_ID) {
                    let a = Account {
                        visibility: settings::Watcher::new(c.user_id.clone()),
                        client: c,
                        path,
                        shown: false,
                    };
                    log!("Conectado a Discord ({})", a.name());
                    accounts.push(a);
                }
            }
        }
        if accounts.is_empty() {
            last_key = None;
            continue;
        }

        // "Compartir actividad" de cada cuenta.
        let mut need_send = false;
        for a in accounts.iter_mut() {
            let on = a.visibility.sharing_enabled();
            if !on && a.shown {
                a.client.clear();
                a.shown = false;
                log!("Compartir actividad desactivado en {}: presencia borrada", a.name());
            } else if on && !a.shown {
                need_send = true;
            }
        }

        let Some(st) = mpris::State::read(&conn) else {
            continue;
        };
        if st.status == "Stopped" || st.title.is_empty() {
            for a in accounts.iter_mut().filter(|a| a.shown) {
                a.client.clear();
                a.shown = false;
            }
            last_key = None;
            continue;
        }

        let key = (st.track_id.clone() + &st.title, st.status.clone());
        let anchor = now() - st.position; // momento en que "empezó" la canción
        let seeked = st.status == "Playing" && (anchor - last_anchor).abs() > 3.0;
        let changed = last_key.as_ref() != Some(&key) || seeked;
        if !changed && !need_send {
            continue;
        }
        if last_sent.is_some_and(|t| t.elapsed() < MIN_GAP) {
            std::thread::sleep(MIN_GAP - last_sent.unwrap().elapsed());
            continue;
        }
        let act = build(&st);
        accounts.retain_mut(|a| {
            if !a.visibility.sharing_enabled() || (!changed && a.shown) {
                return true;
            }
            if a.client.set_activity(act.clone()) {
                a.shown = true;
                true
            } else {
                false
            }
        });
        log!("Actualizado: {} [{}]", st.title, st.status);
        last_key = Some(key);
        last_anchor = anchor;
        last_sent = Some(Instant::now());
    }
}
