# Web access

Settings > Web access serves this library from the desktop app to browsers on the same computer. **Turn on** starts a loopback-only host; its pairing link signs one browser in with an HttpOnly cookie, the host serves the renderer, library assets and library RPC only to paired browsers, **Sign out browsers** rotates the key, and **Turn off** closes the listener. Status: **driven** on 2026-12-04 on Windows 11 (panel open, enable, HTTP/WebSocket probes, reset, off, custom loopback signaling connect/disconnect), and on 2026-12-05 on the Linux box through named controls (open, enable, reset, off). Not driven: the hosted app/account browser end of an "Access from other devices" WebRTC connection, and the self-hosted `bun run serve` mode, which is outside this desktop-app harness. Redriven end to end on 2026-12-24 on the Linux instabox: Turn on, the loopback auth/page/asset/WebSocket probe gates, sign-out inline confirmation and token rotation, Turn off, and post-off connection failure.

## Sub-features

- `web-access-panel` the Settings rail has a **Web access** section. In the desktop app it shows **Open in a browser** with **Turn on**/**Turn off**, and the **Other devices** section below it.
- `web-access-enable` **Turn on** starts the host and reveals **Sign-in link** actions **Copy link**, **Open** and **Sign out browsers**.
- `web-access-pair` the pairing link's token is accepted only from the host's own Origin; pairing sets the cookie. Anonymous `/api/session` is 401, a correct same-origin POST `/api/pair` is 204, paired `/api/session` is 204, `/` serves the renderer, unpaired `/library-assets/…` is 401, and a paired same-origin `/rpc` WebSocket opens.
- `web-access-reset` **Sign out browsers** asks in the inline **Sign out every browser** section; **Sign out** rotates the token and closes existing sockets.
- `web-access-off` **Turn off** persists `enabled:false` and closes the loopback listener.
- `web-access-remote` **Access from other devices** is visible with its distinctly named **Turn on access from other devices** button. With a loopback development signaling server, saving its custom address and turning the switch on creates an Electron network-service connection to that server; turning it off closes the connection. The hosted browser end of the direct connection is not part of this drive.

## How to get to it (user POV)

- Choose **Settings**, then **Web access**. Turn on **Open in a browser** and open or copy its pairing link. The link is a secret: anyone holding it can open the library, so never print it in evidence. **Sign out browsers** invalidates old links. **Turn off** stops the host.
- **Access from other devices** uses the hosted app and signaling server so a browser on another device can connect directly to this computer. Its **Advanced** section accepts a custom `wss://` signaling server, or `ws://` loopback for development.

## Driving it through the app

Preconditions: seeded desktop run, `doctor` all PASS.

- **Open.** `$I command openSettings`, then `$I command click control=settings-web`. Before enabling, `state.controls` lists `web-access` (`Turn on`) and the separate `remote-access` (`Turn on access from other devices`); do not confuse them.
- **Enable.** `$I command click control=web-access`. Its label becomes `Turn off`, and `copy-pairing-link`, `open-pairing-link` and `sign-out-browsers` join. `$I snap <name>`.
- **Probe the host.** With the run live, run `bun .claude/skills/verify-inkling/scripts/web-access-probe.ts` from the worktree. It reads the scratch `web-access.json` without printing the token and must print: anonymous session 401, pair without Origin 403, pair with Origin 204, paired session 204, paired page 200 with `id=root`, unpaired asset 401, websocket `open`.
- **Reset.** `click control=sign-out-browsers`; the inline confirm adds `cancel-sign-out` and `confirm-sign-out`. `click control=confirm-sign-out`; the token in `web-access.json` changes (compare hashes/values without recording either one).
- **Off.** `click control=web-access` again. Its label returns to `Turn on`, `web-access.json` has `enabled:false`, and a request to the remembered loopback port fails to connect (do not require refusal; Windows can time out instead).
- **Custom signaling.** Start `PORT=0 HOST=127.0.0.1 bun packages/signal/src/serve.ts` detached and read its port. Open **Advanced** with `click control=signaling-advanced` (its controls are listed only while it is open), then use agent-desktop's `set-value` on `Signaling server address` for `ws://127.0.0.1:<port>` (`type` is policy-denied there), then `click control=save-signaling-server` and `click control=remote-access`. `netstat` must show an established loopback connection owned client-side by the run's Electron network-service process; **Turn off access from other devices** closes it.

## Gotchas

- The pairing URL and cookie are secrets even in a scratch library. Keep them out of `PROOF.md`, screenshots, committed files and reports; record only token length or that rotation happened.
- The port is assigned dynamically. Do not hardcode or commit it; read `web-access.json` inside the run.
- The desktop's local host binds `127.0.0.1`; remote access is a separate hidden peer window that enables web access and then connects to signaling. A bad custom signaling address is rejected unless it is `wss://` anywhere or `ws://` on loopback.
- In a paired browser the Web access panel cannot control the host: the renderer's desktop-only RPCs are replaced, so the panel shows the "set up on your computer" empty state. The browser client also may not export/import or save screenshots through host-path RPCs.
- A self-hosted library (`bun run serve -- --library-directory …`) uses the same web host but no Electron window. Verify it with its own server harness, not this desktop-app skill.
