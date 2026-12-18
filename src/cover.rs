//! Portada oficial del lanzamiento: la que la discográfica entrega a Apple Music / Deezer.
//! Se busca por álbum + artista; si no coincide, por canción + artista. Nunca se suben
//! archivos tuyos. Resultados cacheados en ~/.cache/mornye-rpc/covers.json.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use crate::log;

const RETRY_MISS: u64 = 86_400; // reintentar búsquedas fallidas una vez al día

fn cache_path() -> String {
    format!("{}/.cache/mornye-rpc/covers.json", crate::home())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn get(url: &str, query: &[(&str, &str)]) -> Option<Value> {
    let mut req = ureq::get(url).timeout(Duration::from_secs(8)).set("User-Agent", "mornye-rpc");
    for (k, v) in query {
        req = req.query(k, v);
    }
    match req.call() {
        Ok(r) => r.into_string().ok().and_then(|s| serde_json::from_str(&s).ok()),
        Err(e) => {
            log!("Búsqueda de portada: {e}");
            None
        }
    }
}

/// Elige el resultado cuyo nombre (álbum o canción) coincide. `need_artist` obliga a
/// que también coincida el artista (búsquedas por canción y coincidencias parciales).
fn pick(items: Vec<(String, String, String)>, name: &str, artist: &str, need_artist: bool) -> Option<String> {
    let (nn, na) = (norm(name), norm(artist));
    let mut best = None;
    let mut best_score = 0;
    for (n, a, url) in items {
        let (n, a) = (norm(&n), norm(&a));
        let exact = n == nn;
        let partial = !nn.is_empty() && !n.is_empty() && (n.contains(&nn) || nn.contains(&n));
        let artist_ok = !na.is_empty() && !a.is_empty() && (a.contains(&na) || na.contains(&a));
        let score = match (exact, partial, artist_ok) {
            (true, _, true) => 4,
            (true, _, false) if !need_artist => 3,
            (false, true, true) => 2,
            _ => 0,
        };
        if score > best_score {
            best = Some(url);
            best_score = score;
        }
    }
    best
}

fn itunes_album(term: &str, album: &str, artist: &str) -> Option<String> {
    let r = get("https://itunes.apple.com/search", &[("term", term), ("entity", "album"), ("limit", "10")])?;
    let items = r["results"].as_array()?.iter().filter_map(|x| {
        Some((
            x["collectionName"].as_str()?.into(),
            x["artistName"].as_str()?.into(),
            x["artworkUrl100"].as_str()?.replace("100x100bb", "600x600bb"),
        ))
    });
    pick(items.collect(), album, artist, false)
}

fn itunes_song(title: &str, artist: &str) -> Option<String> {
    let term = format!("{title} {artist}");
    let r = get("https://itunes.apple.com/search", &[("term", &term), ("entity", "song"), ("limit", "10")])?;
    let items = r["results"].as_array()?.iter().filter_map(|x| {
        Some((
            x["trackName"].as_str()?.into(),
            x["artistName"].as_str()?.into(),
            x["artworkUrl100"].as_str()?.replace("100x100bb", "600x600bb"),
        ))
    });
    pick(items.collect(), title, artist, true)
}

fn deezer_album(term: &str, album: &str, artist: &str) -> Option<String> {
    let r = get("https://api.deezer.com/search/album", &[("q", term), ("limit", "10")])?;
    let items = r["data"].as_array()?.iter().filter_map(|x| {
        Some((
            x["title"].as_str()?.into(),
            x["artist"]["name"].as_str()?.into(),
            x["cover_xl"].as_str()?.into(),
        ))
    });
    pick(items.collect(), album, artist, false)
}

fn deezer_song(title: &str, artist: &str) -> Option<String> {
    let term = format!("{artist} {title}");
    let r = get("https://api.deezer.com/search/track", &[("q", &term), ("limit", "10")])?;
    let items = r["data"].as_array()?.iter().filter_map(|x| {
        Some((
            x["title"].as_str()?.into(),
            x["artist"]["name"].as_str()?.into(),
            x["album"]["cover_xl"].as_str()?.into(),
        ))
    });
    pick(items.collect(), title, artist, true)
}

pub fn url(title: &str, artist: &str, album: &str) -> Option<String> {
    let key = format!("{artist}\u{0}{album}\u{0}{title}");
    let path = cache_path();
    let mut cache: Map<String, Value> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if let Some(hit) = cache.get(&key) {
        let fresh = hit["t"].as_u64().unwrap_or(0) + RETRY_MISS > now();
        if hit["url"].is_string() || fresh {
            return hit["url"].as_str().map(str::to_string);
        }
    }

    let album_term = format!("{album} {artist}");
    let found = (!album.is_empty())
        .then(|| {
            itunes_album(&album_term, album, artist)
                .or_else(|| itunes_album(album, album, artist))
                .or_else(|| deezer_album(&album_term, album, artist))
                .or_else(|| deezer_album(album, album, artist))
        })
        .flatten()
        .or_else(|| itunes_song(title, artist))
        .or_else(|| deezer_song(title, artist));

    log!("Portada: {album} / {title} -> {}", found.as_deref().unwrap_or("(no encontrada)"));
    cache.insert(key, json!({"url": found, "t": now()}));
    let _ = std::fs::create_dir_all(format!("{}/.cache/mornye-rpc", crate::home()));
    let _ = std::fs::write(&path, Value::Object(cache).to_string());
    found
}
