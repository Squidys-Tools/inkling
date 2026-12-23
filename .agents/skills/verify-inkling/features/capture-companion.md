# Background capture companion

The optional capture companion is a small packaged Rust process that keeps accepting browser saves while inkling is closed. It binds only loopback on fixed port 47872, rereads the library's pairing token for each request, writes capture envelopes atomically into `<library>/inbox/`, and never opens SQLite. Settings > Browser extension > **While inkling is closed** controls whether it runs and whether a save wakes inkling or waits quietly for the next launch. Status: **settings surface driven** on 2026-12-17 on Windows 11 in the unpackaged full app (both controls present and correctly disabled with the installed-build message) and redriven on 2026-12-18; **packaged companion smoke passed** on 2026-12-17 through `tools/smoke/companion.ts`. In the 2026-12-18 and 2026-12-21 passes the smoke was **verified-unreachable**: the machine's own installed companion was listening on fixed port 47872, which the smoke's packaged companion must bind (the 2026-12-21 attempt exited with os error 10048). The settings surface was redriven in the 2026-12-21 seeded pass. In the 2026-12-22 pass the smoke was verified-unreachable for the same reason (the packaged companion exited with os error 10048 on the fixed port), and the settings surface was redriven. In the 2026-12-23 pass the port was free and the smoke **passed** again on Windows 11 (`smoke: packaged companion wrote the inbox capture and inkling imported it`); the settings surface was redriven in the same pass. The login-registering settings toggle and tray lifecycle are **verified-unreachable** in the routine harness; see below.

## Sub-features

- `companion-settings` Browser extension settings show **Keep catching saves** (`companion-background`, Off/On) and **When a save arrives** (`companion-wake`, Add now/Add later).
- `companion-capture` the companion accepts token-authenticated capture posts and writes durable 64-hex inbox envelopes; [capture-inbox](./capture-inbox.md) covers how inkling imports them.
- `companion-wake` the wake choice (Add now) launches inkling with `--import-inbox`; Add later passes `--no-wake`, leaving the envelope for the next launch.
- `companion-login` when enabled in an installed non-portable build, main registers the companion for login and leaves it running when inkling quits.
- `companion-tray` the tray icon (`inkling capture companion`) has **Open inkling**, which starts the app against the same library, and **Quit**, which exits the companion.
- `companion-quit` the token-authenticated `/v1/quit` endpoint stops it; update and uninstall paths use their own exact-process handoffs.

## How to get to it (user POV)

- Open **Settings > Browser extension**. Under **While inkling is closed**, turn on **Keep catching saves**. Browser saves then still reach this library while inkling is closed.
- **When a save arrives** chooses **Add now** (import now through the windowless `--import-inbox` run) or **Add later** (leave it in the inbox for the next launch). A window appears only for separate user-visible intent.
- Portable and unpackaged builds never register the companion.
- A paired browser extension tries the fixed companion port first, then the app receiver; if neither accepts the capture it falls back to the `inkling://` capture link where that is possible. The extension itself still runs in a real browser and is outside this desktop driver. The companion tray menu is an OS surface outside the desktop window driver.

## Driving it through the app

Preconditions: seeded desktop run, `doctor` all PASS.

- `$I command openSettings`, then `$I command click control=settings-extension` → route `/?settings=extension`.
- Read `$I state`: `companion-background` has options `off`/`on`, and `companion-wake` has options `wake`/`defer`. `$I snap <name>` shows the **While inkling is closed** section.
- In the unpackaged development app both controls are disabled, `companion-background` reads `off`, `companion-wake` reads `wake`, and the status says background capture is available only in installed release builds. That disabled state is the correct routine drive, not a product failure.
- Do not use a developer machine's real installed app for this feature. Enabling it writes a login entry and starts a process meant to outlive inkling.

## Packaged smoke proof

After `.artifacts/electron/win-unpacked` exists, run:

```sh
bun tools/smoke/companion.ts
```

The smoke uses a scratch library and starts the packaged app and companion directly, so it does not register a login item. It must print `smoke: packaged companion wrote the inbox capture and inkling imported it`. It proves the companion health endpoint, a token-authenticated capture accepted with 202, the hex inbox envelope, the running app's `--import-inbox` handoff/import, and token-authenticated companion shutdown. This is process-level coverage for the companion binary and inbox contract, not a substitute for the settings lifecycle drive. On 2026-12-17 it passed on Windows 11.

The companion port is fixed with no override, so the smoke needs 47872 free. On a machine whose real installed companion is already listening there — the developer's own background capture, registered at login — the packaged companion cannot bind (os error 10048 on Windows) and the smoke cannot pass. Never kill the real companion to free the port; on such a machine the smoke is verified-unreachable, and the inbox-import contract it covers is redriven live through [capture-inbox](./capture-inbox.md) instead.

## Verified-unreachable prerequisite

The settings toggle's real On path is not part of the routine drive: it requires an installed non-portable build and registers a Windows Run key, macOS LaunchAgent, or Linux XDG autostart entry, then leaves a tray process running after the app exits. The installer harness uses a test companion login value in its generated installer script, so install cleanup does not exercise production registration. Until the harness has a machine-level isolation for login-entry and user-session tray side effects, treat the real toggle, tray menu and login lifecycle as verified-unreachable rather than driving them on a developer machine. Unit coverage lives in `apps/desktop/src/companion.test.ts`, `companion-login.test.ts`, `companion-linux.test.ts`, and the update/installer tests.

## Gotchas

- The companion writes only inbox envelopes; it never imports into SQLite itself. The import contract and rejection matrix belong to [capture-inbox](./capture-inbox.md).
- It rereads the pairing token for each request. A token rotation therefore cuts off old browsers without restarting the process.
- On an AppImage, main keeps an exact current copy in the user's cache because the packaged executable inside the temporary mount has no stable path.
- Windows update install deliberately leaves the companion running until the installer starts; the installer closes, backs up, replaces, and restarts or restores it. Non-Windows verified handoffs ask it to quit first and restore the user's state after a canceled or failed handoff.
