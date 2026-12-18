use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use crate::log;

pub struct Client {
    sock: UnixStream,
    pub user_id: Option<String>,
    nonce: u64,
}

fn socket_dirs() -> Vec<String> {
    let base = std::env::var("XDG_RUNTIME_DIR")
        .unwrap_or_else(|_| format!("/run/user/{}", unsafe_uid()));
    vec![
        base.clone(),
        format!("{base}/app/com.discordapp.Discord"),
        format!("{base}/app/dev.vencord.Vesktop"),
        format!("{base}/snap.discord"),
        "/tmp".into(),
    ]
}

fn unsafe_uid() -> u32 {
    // Sin libc: el uid de /proc/self.
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("Uid:")).map(str::to_string))
        .and_then(|l| l.split_whitespace().nth(1).and_then(|u| u.parse().ok()))
        .unwrap_or(1000)
}

/// Rutas de los sockets IPC de Discord que existen ahora mismo (uno por cuenta en Phoenix).
pub fn socket_paths() -> Vec<String> {
    let mut v = Vec::new();
    for dir in socket_dirs() {
        for i in 0..10 {
            let path = format!("{dir}/discord-ipc-{i}");
            if Path::new(&path).exists() {
                v.push(path);
            }
        }
    }
    v
}

impl Client {
    pub fn connect(path: &str, client_id: &str) -> Option<Client> {
        let sock = UnixStream::connect(path).ok()?;
        let _ = sock.set_read_timeout(Some(Duration::from_secs(5)));
        let mut c = Client { sock, user_id: None, nonce: 0 };
        c.send(0, &json!({"v": 1, "client_id": client_id})).ok()?;
        match c.recv() {
            Ok(r) if r["evt"] == "READY" => {
                c.user_id = r["data"]["user"]["id"].as_str().map(str::to_string);
                Some(c)
            }
            Ok(r) => {
                log!("Discord rechazó el handshake: {r}");
                None
            }
            Err(_) => None,
        }
    }

    fn send(&mut self, op: u32, payload: &Value) -> std::io::Result<()> {
        let data = payload.to_string();
        let mut buf = Vec::with_capacity(8 + data.len());
        buf.extend_from_slice(&op.to_le_bytes());
        buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
        buf.extend_from_slice(data.as_bytes());
        self.sock.write_all(&buf)
    }

    fn recv(&mut self) -> std::io::Result<Value> {
        let mut hdr = [0u8; 8];
        self.sock.read_exact(&mut hdr)?;
        let len = u32::from_le_bytes(hdr[4..8].try_into().unwrap()) as usize;
        let mut body = vec![0u8; len];
        self.sock.read_exact(&mut body)?;
        serde_json::from_slice(&body).map_err(|e| std::io::Error::new(ErrorKind::InvalidData, e))
    }

    /// Envía SET_ACTIVITY (None = borrar). Devuelve false si se perdió la conexión.
    fn command(&mut self, activity: Value) -> bool {
        self.nonce += 1;
        let msg = json!({
            "cmd": "SET_ACTIVITY",
            "args": {"pid": std::process::id(), "activity": activity},
            "nonce": self.nonce.to_string(),
        });
        if let Err(e) = self.send(1, &msg) {
            log!("Discord: {e}");
            return false;
        }
        match self.recv() {
            Ok(r) => {
                if r["evt"] == "ERROR" {
                    log!("Discord ERROR: {}", r["data"]);
                }
                true
            }
            Err(e) => {
                log!("Discord: {e}");
                false
            }
        }
    }

    pub fn set_activity(&mut self, activity: Value) -> bool {
        self.command(activity)
    }

    pub fn clear(&mut self) {
        self.command(Value::Null);
    }

    /// ¿Sigue Discord al otro lado del socket? (sin bloquear)
    pub fn alive(&mut self) -> bool {
        if self.sock.set_nonblocking(true).is_err() {
            return false;
        }
        let mut hdr = [0u8; 8];
        let r = self.sock.read(&mut hdr);
        let _ = self.sock.set_nonblocking(false);
        match r {
            Ok(0) => false,
            Ok(n) => {
                // evento no pedido: leer el resto y descartarlo
                if self.sock.read_exact(&mut hdr[n..]).is_err() {
                    return false;
                }
                let len = u32::from_le_bytes(hdr[4..8].try_into().unwrap()) as usize;
                self.sock.read_exact(&mut vec![0u8; len]).is_ok()
            }
            Err(e) => e.kind() == ErrorKind::WouldBlock,
        }
    }
}
