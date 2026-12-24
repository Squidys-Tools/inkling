# Keep running in the tray

The library service (`apps/desktop/src/service`) is a background Node process, run by Electron's own binary, that owns the library, the capture receiver, the inbox and the screenshot watcher. The app starts it and connects to it. With Settings > Browser extension > **Keep running in the tray** off, the default, it ends with the app. On, quitting ends every Electron UI process and leaves the service with the Rust tray helper (`apps/companion`), and a login entry starts inkling with `--background`. Status: **driven** on 2026-12-23 on Linux, against the packaged build under Xvfb with scratch libraries (not through this driver); **packaged smoke passed** there and in CI on Windows and macOS through `tools/smoke/companion.ts`. The setting turned on under Windows or macOS, the AppImage and the tray menu's two items have not been driven. The Settings > Browser extension surface was redriven on 2026-12-24 on the Linux instabox, including the unavailable unpacked controls and diagnostics text; on Windows 11 the same day, `bun tools/smoke/companion.ts` passed against the packaged build (receiver save, service shutdown, tray-helper exit, and the earlier-sign-in inbox import).

## Sub-features

- `keep-running-setting` Browser extension settings show **Keep running in the tray** (`keep-running`, Off/On) and its status line.
- `service-capture` with the app closed, an authenticated post to the pairing receiver is saved and its jobs run.
- `service-reconnect` the app connects to a service that is already there, replaces one left by another build, and restarts one that died.
- `service-recycle` with no app connected, the service restarts its worker after a minute without work, to give back model memory.
- `service-login` turning the setting on adds the login entry; off removes it. The setting of the earlier capture companion carries over.
- `service-tray` the tray icon has **Open inkling** and **Quit**, which ends the app and the service.

## How to get to it (user POV)

- Open **Settings > Browser extension** and turn on **Keep running in the tray** under **After you quit**. Close inkling. Browser saves still arrive.
- Portable and unpackaged builds cannot turn it on.

## Driving it through the app

Preconditions: seeded desktop run, `doctor` all PASS.

- `$I command openSettings`, then `$I command click control=settings-extension` → route `/?settings=extension`.
- Read `$I state`: `keep-running` has options `off`/`on`. `$I snap <name>` shows the **After you quit** section.
- In the unpackaged development app the control is disabled, reads `off`, and the status says it works only in installed release builds. That is the correct routine drive, not a product failure.
- A development run still uses the service: `electron.log` shows the library's lines, and `cleanup` leaves no process naming `.dev`, since the service exits with the app.
- Do not use a developer machine's real installed app for this feature. Enabling it writes a login entry and starts a process meant to outlive inkling.

## Packaged smoke proof

After `bun tools/repo/dist.ts dir`, run:

```sh
bun tools/smoke/companion.ts
```

The smoke uses a scratch library and never turns the setting on, so it registers no login entry. It covers a save through the packaged service's receiver, the service exiting after its app is killed, the tray helper exiting with its input, and an earlier companion's login command starting `--background`. It needs the pairing receiver's port free.

## Verified-unreachable prerequisite

The setting's real On path is not part of the routine drive: it needs an installed non-portable build and registers a Windows Run key, macOS LaunchAgent or Linux XDG autostart entry, then leaves processes running after the app exits. To drive it on a disposable machine, run the packaged app with a scratch `--user-data-dir` and `HOME`. Unit coverage lives in `apps/desktop/src/login-entry.test.ts`, `service/idle-worker.test.ts` and `updates/install-with-service.test.ts`.

## Gotchas

- The login entry keeps the earlier companion's names (`inkling companion` in the Run key), so it replaces that entry and the installer's restart after an update keeps working.
- On an AppImage the service is a run of the image of its own, because the first run's mount goes with it.
- Screen capture and access from a phone need the app open.
