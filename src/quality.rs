use rusqlite::{Connection, OpenFlags, OptionalExtension};

type Row = (Option<String>, Option<i64>, Option<i64>, Option<i64>);

/// Calidad del archivo según la biblioteca de Mornye, p. ej. "FLAC · 16-bit/44.1 kHz".
pub fn lookup(title: &str, artist: &str, album: &str, art: Option<&str>) -> Option<String> {
    let path = format!("{}/.local/share/com.zarz.mornye/local_library.db", crate::home());
    let db = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let map = |r: &rusqlite::Row| -> rusqlite::Result<Row> { Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)) };
    let mut row: Option<Row> = db
        .query_row(
            "SELECT format, bit_depth, sample_rate, bitrate FROM library \
             WHERE track_name=?1 AND album_name=?2 ORDER BY (artist_name=?3) DESC LIMIT 1",
            (title, album, artist),
            map,
        )
        .optional()
        .ok()?;
    if row.is_none() {
        if let Some(art) = art {
            row = db
                .query_row(
                    "SELECT format, bit_depth, sample_rate, bitrate FROM library \
                     WHERE track_name=?1 AND cover_path=?2 LIMIT 1",
                    (title, art),
                    map,
                )
                .optional()
                .ok()?;
        }
    }
    let (fmt, depth, rate, kbps) = row?;
    let khz = |r: i64| {
        let k = r as f64 / 1000.0;
        if k.fract() == 0.0 { format!("{k:.0}") } else { format!("{k}") }
    };
    let mut parts = vec![fmt.unwrap_or_else(|| "?".into()).to_uppercase()];
    match (depth, rate) {
        (Some(d), Some(r)) if d > 0 && r > 0 => parts.push(format!("{d}-bit/{} kHz", khz(r))),
        (_, Some(r)) if r > 0 => parts.push(format!("{} kHz", khz(r))),
        _ => {}
    }
    if let (Some(k), None | Some(0)) = (kbps, depth) {
        if k > 0 {
            parts.push(format!("{k} kbps"));
        }
    }
    Some(parts.join(" · "))
}
