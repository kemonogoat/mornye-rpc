//! Lee el ajuste "Compartir actividad" (Actividad → Privacidad de la actividad) del caché
//! local de Discord. Hoy solo el cliente nuevo (Discord Phoenix) lo guarda en SQLite:
//!   ~/.local/share/discord-phoenix/store/<user_id>/cache.sqlite
//!   tabla user_settings_proto, k = 'settings.preloaded' (protobuf PreloadedUserSettings)
//!   campo 11 (status) → campo 3 (show_current_game, google.protobuf.BoolValue)
//! Si el archivo no existe (otro cliente), se asume activado.

use std::time::SystemTime;

use rusqlite::{Connection, OpenFlags};

#[derive(Default)]
pub struct Watcher {
    db: Option<String>,
    stamp: Option<(SystemTime, SystemTime)>,
    enabled: bool,
}

fn mtime(p: &str) -> SystemTime {
    std::fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

impl Watcher {
    pub fn new(user_id: Option<String>) -> Watcher {
        let db = user_id
            .map(|id| format!("{}/.local/share/discord-phoenix/store/{id}/cache.sqlite", crate::home()))
            .filter(|p| std::path::Path::new(p).exists());
        Watcher { db, stamp: None, enabled: true }
    }

    /// Barato: solo vuelve a leer la base de datos si cambió (mtime).
    pub fn sharing_enabled(&mut self) -> bool {
        let Some(db) = &self.db else { return true };
        let stamp = (mtime(db), mtime(&format!("{db}-wal")));
        if self.stamp != Some(stamp) {
            self.stamp = Some(stamp);
            if let Some(v) = read(db) {
                self.enabled = v;
            }
        }
        self.enabled
    }
}

fn read(db: &str) -> Option<bool> {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let blob: Vec<u8> = c
        .query_row("SELECT v FROM user_settings_proto WHERE k='settings.preloaded'", [], |r| r.get(0))
        .ok()?;
    let status = field(&blob, 11)?.unwrap_or(&[]);
    Some(match field(status, 3)? {
        None => true,                                         // nunca tocado: por defecto activado
        Some(bv) => matches!(varint_field(bv, 1), Some(v) if v != 0), // BoolValue vacío = false
    })
}

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut r = 0u64;
    for shift in (0..64).step_by(7) {
        let x = *b.get(*i)?;
        *i += 1;
        r |= ((x & 0x7f) as u64) << shift;
        if x < 0x80 {
            return Some(r);
        }
    }
    None
}

/// Busca un campo length-delimited. Some(None) = no está; None = protobuf corrupto.
fn field(b: &[u8], want: u64) -> Option<Option<&[u8]>> {
    let mut i = 0;
    while i < b.len() {
        let key = varint(b, &mut i)?;
        let (f, wire) = (key >> 3, key & 7);
        match wire {
            0 => {
                varint(b, &mut i)?;
            }
            1 => i += 8,
            5 => i += 4,
            2 => {
                let len = varint(b, &mut i)? as usize;
                let data = b.get(i..i + len)?;
                i += len;
                if f == want {
                    return Some(Some(data));
                }
            }
            _ => return None,
        }
    }
    Some(None)
}

fn varint_field(b: &[u8], want: u64) -> Option<u64> {
    let mut i = 0;
    while i < b.len() {
        let key = varint(b, &mut i)?;
        match key & 7 {
            0 => {
                let v = varint(b, &mut i)?;
                if key >> 3 == want {
                    return Some(v);
                }
            }
            1 => i += 8,
            5 => i += 4,
            2 => i += varint(b, &mut i)? as usize,
            _ => return None,
        }
    }
    None
}
