# Self-hosting a library

A self-hosted library runs the library and its worker without the desktop app and serves it to browsers only. It needs Bun and a clone of this repository.

```sh
bun install
bun run serve -- --library-directory /srv/inkling
```

`serve` builds the renderer, opens (or creates) the library in that directory, and prints a pairing link. Opening the link signs a browser in; anyone with the link can open the library, so keep it private. The first image or search downloads the models once into `<library-directory>/models`.

| Flag | Default | |
| --- | --- | --- |
| `--library-directory` | required | Holds `library.sqlite3`, `assets/`, `models/`, `logs/` and `web-access.json`. |
| `--host` | `127.0.0.1` | The address to listen on. Use `0.0.0.0` only inside a container or behind a firewall. |
| `--port` | the last one, or any free port | A port given here is used or the server fails; it never moves. |
| `--public-url` | | The address browsers use through your proxy, so the printed link points there. |
| `--new-link` | | Makes a new pairing link and signs every browser out. |

The server speaks plain HTTP. Put TLS in front of it with Tailscale Serve or a reverse proxy that sets `X-Forwarded-Host` and `X-Forwarded-Proto`; the cookie is marked `Secure` when the proxy says the request came over HTTPS. Without TLS, the pairing cookie crosses the network in the clear.

The server keeps the same log as the desktop app, in `<library-directory>/logs/inkling.log`, and prints it to stderr. It never holds the pairing link or anything saved in the library.

`bun run serve:rust` takes the same flags and runs the library on the Rust service instead. It needs a Rust toolchain, and its first build takes several minutes. On macOS, use this one: Bun runs on the system's SQLite there, which cannot load the search extension that `serve` needs. Both open the same library folder, one at a time, and keep the same pairing link, so you can switch back.

`Ctrl+C` or `SIGTERM` stops it cleanly: running jobs go back on the queue and resume on the next start. Back the library up by stopping the server and copying the directory.
