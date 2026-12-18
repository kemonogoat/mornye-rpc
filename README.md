# mornye-rpc

Discord Rich Presence para el reproductor [Mornye](https://github.com/mornyeapp/Mornye) en Linux. Escrito en Rust, muy ligero.

- **Escuchando** con la portada oficial del álbum y el logo de Mornye en la esquina
- Canción, artista, calidad (`FLAC · 16-bit/44.1 kHz`, `MP3 · 44.1 kHz · 320 kbps`), álbum (al pasar el ratón por la portada)
- Barra de progreso con minuto actual/total; ⏸ en pausa
- Solo se conecta a Discord cuando **Mornye y Discord están abiertos a la vez**; si no, duerme bloqueado en D-Bus (0 % CPU)
- Respeta **Compartir actividad** de Discord: si lo desactivas, borra la presencia (lo lee del caché local de Discord Phoenix)
- No hace falta crear una app de Discord: usa la de Mornye

## Portadas

Discord solo muestra imágenes por URL, así que se usa la portada oficial que la discográfica entrega a **Apple Music (iTunes)** o **Deezer**, buscada por álbum + artista o por canción + artista. Nunca se suben archivos. Caché en `~/.cache/mornye-rpc/covers.json`.

## Instalar

```sh
cargo build --release
install -Dm755 target/release/mornye-rpc ~/.local/bin/mornye-rpc
install -Dm644 contrib/mornye-rpc.service ~/.config/systemd/user/mornye-rpc.service
systemctl --user daemon-reload
systemctl --user enable --now mornye-rpc
```

Requiere `dbus` y `sqlite` (los trae cualquier escritorio). Logs: `journalctl --user -u mornye-rpc -f`.

No actives a la vez el Rich Presence integrado de Mornye: usan la misma app de Discord.

## Licencia

MIT
