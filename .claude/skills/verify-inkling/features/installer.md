# Windows setup window

`inkling-setup-<version>-win-<arch>.exe` (`apps/setup`, packed by `tools/installer/pack.ts`) shows a branded window over the silent NSIS installer: Install, a progress bar, "You're all set" with a 3 s countdown that opens inkling, or "Setup didn't finish" with Try again and Copy details. Status: **driven** on Windows 11, the only system it exists on: the success leg, the failure leg with its rollback, retry and Copy details, and cleanup.

## Sub-features

- `setup-welcome` the window opens on Install; each screen's own buttons appear only while it shows, but the capsule `Minimize`/`Close` are in the tree on every screen (Close only disappears while installing).
- `setup-progress` the bar follows the percentage of changed bytes `inkling-install.exe` has unpacked, between 5% and 95%; comparing files, closing inkling and the swap have no measure. An install over the same version unpacks nothing, so its bar goes straight to done. `$I progress` resamples it at tenths of the run.
- `setup-ready` success shows "You're all set" and the countdown sends `open`.
- `setup-failed` an install that leaves no `inkling.exe` shows "Setup didn't finish" with the reason.
- `setup-close` the page's Close button closes the window on every screen except installing — where it is hidden and the stub also refuses `close`/`quit` IPC and `CloseRequested`, so the window cannot be closed at all while the install runs.

## How to get to it (user POV)

- Run the downloaded setup exe. `/S` skips the window and runs NSIS silently; with no WebView2 the stub falls back to the stock NSIS UI. Updates never show it (`quitAndInstall` is silent).

## Driving it with instance.ts

Preconditions: `.artifacts/electron/win-unpacked` from `bun run dist` (any recent build; the payload's content does not matter — but its first run also prepares the model assets, a long one-time download), Rust (MSVC or GNU host toolchain), and a worktree path without spaces — `/D=` reaches NSIS unquoted, so `launch` refuses a path with a space outright.

- `$I launch --installer` writes packaging progress to stderr and one ready JSON object to stdout. It builds a test-identity NSIS from `win-unpacked` once (about 2 min; cached in `.artifacts/setup-verify/` until `app.asar`, `build/installer.nsh`, `apps/installer/src` or `instance.ts` changes), packs the current stub and UI around it, copies `WebView2Loader.dll` from the cargo build's `webview2-com-sys` OUT_DIR beside the exe (a stub built with a windows-gnu toolchain imports it and cannot start without it; MSVC links it statically), and opens the window with `/D=<run>/install`. `$I doctor` checks the window.
- `$I ad click "$($I ref button Install)"`. Screens are asserted with `ref`: `Install` on welcome, `Open now` on ready, `Try again` on failed; each is found only while its screen shows.
- `$I progress` reads the stub's samples for the latest install attempt: the bar at each tenth of the elapsed duration (tenths of the real duration once finished). Duration depends on payload size and antivirus scanning (tens of seconds in the 2026-12-15 Windows passes), so do not assert a fixed range. A successful install ends at 95% (the last 5% stands for the unmeasured close-and-swap); once unpacking starts the samples climb monotonically, while early rows can sit at 0% during the temp copy. `progress.log` opens with a `start nsis=<len> installed=<bytes>` line before the samples. A retry appends another `start` after the temp copy; until that line appears, `progress` is still reading the previous attempt.
- The ready screen self-closes ~3 s after `Open now` appears, faster than a `ref` plus a separate `shot` (each is a process spawn): poll `ref button "Open now"` and take the shot in the same loop, or accept `open` in `progress.log` as the proof — under the harness the stub logs `open`, starts nothing, and closes.
- Proof of install: `<run>/install/inkling.exe` exists, and `reg query HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\bbf65adc-c826-4291-bfd0-9e266345089d` names `inkling setup verify`. After cleanup, also confirm the real `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value `inkling companion` is unchanged (normally still absent on a machine without background capture); the test installer must never create or remove that production value.
- `$I launch --installer --fail` puts a file where the install folder goes. `inkling-install.exe` (`apps/installer`) cannot use it as a folder, so the installer exits 6 before it registers anything; the window shows "Setup didn't finish" / "Setup couldn't write inkling's files to <dir>" (`failure` in `apps/setup/src/main.rs` holds the other reasons — only this one is driven). Proof: both `reg query` keys under the guid (Uninstall and `HKCU\Software\<guid>`) are missing while that screen shows. `Try again` re-runs the same install — under `--fail` the blocking file is still there, so it lands back on the failed screen, not on ready.
- Close: `$I ad click "$($I ref button Close --in "$($I ref group 'Chrome Legacy Window')")"`. The hidden native title bar also has Minimize and Close, so unscoped `ref button Close` finds several.

## Isolation

The test identity has its own appId, package name, NSIS guid, uninstall name and shortcut name, no `inkling://` handler and no shortcuts, and installs under `.dev`, so the user's install, link handler, shortcuts and updater cache (`%LOCALAPPDATA%\inkling-updater`) are untouched. The names matter: a failed install deletes `<shortcutName>.lnk` from the Start Menu and desktop, and every install copies itself into `<package name>-updater`. `INKLING_SETUP_DEV` (set only by `launch --installer`) keeps the countdown from starting the installed app, which would open the user's real library. The production uninstaller removes the generic `inkling companion` login value, so the harness builds the test NSIS from a generated copy of `build/installer.nsh` whose one change is the test value `inkling companion setup verify`; if that production define is missing the harness refuses rather than risking the developer's background-capture login entry. `cleanup` runs the test uninstaller in place, refuses if either of the guid's keys survives, and removes the test identity's own `inkling-setup-verify-updater` folder. It never deletes them itself: a key left by a failed install is a regression in `build/installer.nsh`. The test NSIS rebuilds when `app.asar`, `build/installer.nsh`, `apps/installer/src` or `instance.ts` changes.

## Gotchas

- `$I snap` cannot record this window: it reads the app driver's pairing token, which an installer run never has, and fails ENOENT. Record every setup screen with `$I shot` (the OS screenshot) instead — proven 2026-12-18.
- `tree` on this window sometimes lists another Chromium window's controls (an agent-desktop mix-up between Chromium content panes), and the WebView2 content can transiently read `about:blank` right after a screen change — `ref` is not affected and a fresh `tree` settles; trust `ref` and screenshots.
- `tree` and doctor use `--max-depth 25`: WebView2 nests the page past agent-desktop's default of 10.
- A launch right after repacking can wait on an antivirus scan of the hundreds-of-MB exe; `launch` allows 90 s.
- Copy details was driven 2026-11-24 on the failed screen: the clipboard carries the `Setup couldn't write …` reason text. Minimize is not driven.
- The bar sits at 0% for the first seconds after Install while the stub copies the hundreds-of-MB NSIS to temp; that copy is not counted yet.
- A stub built with a windows-gnu toolchain and packed outside `launch` (e.g. `pack.ts` by hand, or `bun run dist win` — the plain `dist` is the `dir` target and packs nothing) has no `WebView2Loader.dll` beside it and dies at startup with a Windows system error before `main` runs. Use `launch --installer`, or build with `cargo +stable-msvc`. CI builds with MSVC, so released installers are unaffected. `buildTestNsis` is x64-only (`--x64`): an arm64 host's `win-unpacked` would mismatch.
- The GitHub release ships two Windows exes: this packed `inkling-setup-<v>-win-<a>.exe` window and the raw `inkling-<v>-win-<a>.exe` NSIS the updater consumes via `latest.yml`; only the packed one shows the branded UI.
- The `open` log line proves the ready screen's action fired — both the countdown and an `Open now` click write it.
