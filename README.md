# mornye-rpc

Discord Rich Presence para el reproductor [Mornye](https://github.com/mornyeapp/Mornye) en Linux. Muestra en Discord lo que se está escuchando, con la portada del álbum, los datos de la pista y la calidad de audio. Está escrito en Rust y su consumo de recursos es mínimo.

## Características

- Actividad **«Escuchando»** con la portada oficial del álbum y el logo de Mornye superpuesto.
- Título, artista, álbum y calidad del archivo (por ejemplo, `FLAC · 16-bit/44.1 kHz` o `MP3 · 44.1 kHz · 320 kbps`).
- Barra de progreso con tiempo transcurrido y duración total. Al pausar, la presencia desaparece.
- **Activación condicional:** solo se conecta a Discord cuando Mornye y Discord están abiertos a la vez. El resto del tiempo permanece en espera de eventos D-Bus, sin consumo de CPU.
- **Respeta la privacidad:** si se desactiva «Compartir actividad» en Discord, la presencia se retira automáticamente (detectado a través de la caché local de Discord Phoenix).
- **Varias cuentas:** con Discord Phoenix y varias cuentas abiertas, la presencia se muestra en todas; cada una respeta su propio ajuste de «Compartir actividad».
- No requiere crear una aplicación de Discord: utiliza la de Mornye.

## Portadas

Discord solo admite imágenes por URL, por lo que se utiliza la portada oficial publicada por la discográfica en **Apple Music (iTunes)** o **Deezer**, buscada por álbum y artista o, en su defecto, por canción y artista. No se sube ningún archivo local. Los resultados se guardan en caché en `~/.cache/mornye-rpc/covers.json`.

## Instalación

```sh
cargo build --release
install -Dm755 target/release/mornye-rpc ~/.local/bin/mornye-rpc
install -Dm644 contrib/mornye-rpc.service ~/.config/systemd/user/mornye-rpc.service
systemctl --user daemon-reload
systemctl --user enable --now mornye-rpc
```

Requiere `dbus` y `sqlite`, presentes en cualquier escritorio Linux. Registros: `journalctl --user -u mornye-rpc -f`.

No debe usarse junto con el Rich Presence integrado de Mornye, ya que ambos comparten la misma aplicación de Discord.

## Licencia

Distribuido bajo la [Apache License 2.0](LICENSE). El software se proporciona «tal cual», sin garantías de ningún tipo.
