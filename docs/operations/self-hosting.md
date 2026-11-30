# Self-hosting a library

A self-hosted library runs the library and its worker without the desktop app and serves it to browsers only. It needs Bun and a clone of this repository.

```sh
bun install
bun run serve -- --library-directory /srv/inkling
```

`serve` builds the renderer, opens (or creates) the library in that directory, and prints a pairing link. Opening the link signs a browser in; anyone with the link can open the library, so keep it private. The first image or search downloads the models once into `<library-directory>/models`.

| Flag | Default | |
| --- | --- | --- |
| `--library-directory` | required | Holds `library.sqlite3`, `assets/`, `models/` and `web-access.json`. |
| `--host` | `127.0.0.1` | The address to listen on. Use `0.0.0.0` only inside a container or behind a firewall. |
| `--port` | the last one, or any free port | A port given here is used or the server fails; it never moves. |
| `--public-url` | | The address browsers use through your proxy, so the printed link points there. |
| `--new-link` | | Makes a new pairing link and signs every browser out. |
| `--tls-cert`, `--tls-key` | | Serve HTTPS directly with this certificate and key (PEM files). |
| `--relay` | | Reach the library through a relay (see below). Needs TLS, `--public-url` and `INKLING_RELAY_TOKEN`. |

Without `--tls-cert`, the server speaks plain HTTP. Put TLS in front of it with Tailscale Serve or a reverse proxy that sets `X-Forwarded-Host` and `X-Forwarded-Proto`; the cookie is marked `Secure` when the proxy says the request came over HTTPS. Without TLS, the pairing cookie crosses the network in the clear.

`Ctrl+C` or `SIGTERM` stops it cleanly: running jobs go back on the queue and resume on the next start. Back the library up by stopping the server and copying the directory.

## Reaching a library through a relay

A library behind a home router cannot take connections. A relay on a server with a public address can pass them in: the library dials out to the relay and keeps a tunnel open, and the relay forwards each browser connection for the library's hostname through it. The relay reads only the hostname a browser asks for from the TLS handshake. TLS ends in the library, so the relay never sees a request, the pairing cookie or anything in the library.

On the relay's server, with a wildcard DNS record such as `*.inkling.example` pointing at it:

```sh
bun run relay -- add desk.inkling.example --config /srv/relay.json   # prints the library's token once
bun run relay -- serve --config /srv/relay.json                      # browsers on 443, libraries on 8080
```

`--public-port` and `--control-port` change the two ports, and `--host` the address. Libraries authenticate with their token over the control port, so put that port behind TLS, for example with a reverse proxy that forwards WebSockets. `remove <hostname>` revokes a library: its tunnel closes at its next connection and its token stops working. Changes to the config file apply without a restart.

On the library's machine, with a certificate for its hostname (from any ACME client using a DNS challenge, since the relay cannot answer an HTTP one for the library):

```sh
INKLING_RELAY_TOKEN=<token> bun run serve -- --library-directory /srv/inkling   --tls-cert desk.pem --tls-key desk-key.pem   --public-url https://desk.inkling.example --relay wss://relay.inkling.example/
```

The library reconnects by itself when the relay restarts, and stops trying when the relay refuses its token.
