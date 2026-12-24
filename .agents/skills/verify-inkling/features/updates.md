# Updates

Settings > Updates shows the running version, its channel, a manual **Check for updates** action, the opt-in **Automatic updates** switch, and, under **Advanced**, the **Update channel** choice. Status: **panel driven** on 2026-12-15 on Windows 11 in the unpackaged full app: the rail opened the panel, the current-version hero, disabled manual action, `update-channel` (`latest`/`nightly`, value `nightly`) and `automatic-updates` (`off`/`on`, value `off`) controls were present, and the panel explained that updates need an installed release build with a configured feed. The real check/download/install path is **verified-unreachable** in this routine harness; see below. The Settings > Updates section was redriven on 2026-12-24 on the Linux instabox: the manual check, automatic-updates (`off`) and update-channel (`nightly`) controls were present but disabled in the unpackaged app; the supported-installer-only paths remain unreachable.

## Sub-features

- `updates-panel` the Settings rail has an **Updates** section with current version and status.
- `updates-check` **Check for updates** asks the feed once; inkling also checks once each time it opens, never on a schedule.
- `updates-channel` **Alpha** (`latest`) is the regular product; **Nightly** (`nightly`) accepts only newer nightly versions. Switching back to Alpha never downgrades.
- `updates-automatic` **Automatic updates** is off by default. When on, a successful check that finds an acceptable update starts the same verified download at once; turning it on while one is already available does the same.
- `updates-install` installation never runs in the middle of a session. A verified download installs as inkling quits; automatic installation does not relaunch the app.

## How to get to it (user POV)

- Choose **Settings**, then **Updates**. By default, checking, downloading, canceling and installing are separate user actions. Automatic updates only changes when the download starts; it never installs mid-session.
- An unpackaged build (`bun run dev:app`) always runs Nightly and ignores the saved channel because the installed app can share the library's `updates.json`.

## Driving it through the app

Preconditions: seeded desktop run, `doctor` all PASS.

- `$I command openSettings`, then `$I command click control=settings-updates` → route `/?settings=updates`.
- Read `$I state`: `update-channel` is listed only once `click control=updates-advanced` opens **Advanced**; it has options `latest`/`nightly`; `automatic-updates` has options `off`/`on`. While no update is available the action is `check-for-updates`; an available or in-flight update instead exposes `download-update`, `cancel-download` or `install-update`. `$I snap <name>` is the visual evidence.
- In the unpackaged development app all three are disabled and `update-channel` reads `nightly`; the hero says updates are available only in installed release builds with a configured feed. That disabled state is the correct drive for a normal maintenance run, not a product failure.
- Do not mutate these controls in the unpackaged app. A real mutation belongs in a packaged harness with an isolated update feed.

## Verified-unreachable prerequisite

A real UI end-to-end update needs an installed, supported Windows or Linux build with a configured update feed and a test version to download. The installer verification identity does not carry a release feed, and a real install would replace files and quit/restart the app under test. The macOS build is ad-hoc signed and never checks for updates. For those reasons the routine desktop skill does not drive a real check, download, cancel, install, automatic quit-install, Linux PolicyKit prompt, or sidebar update row. `tools/smoke/update-feed.ts` covers the Linux updater controller against loopback feeds, including SHA512 rejection, AppImage replacement in scratch, Debian metadata, cancellation and channels; `apps/desktop/src/updates/controller.test.ts` and `app-updates.test.ts` cover the automatic opt-in and quit-install state machine. Neither is the Settings UI end-to-end drive.

## Gotchas

- A successful check is authoritative: if it no longer offers the downloaded version, that download cannot install.
- Quit-time eligibility is fixed when quit begins. Work active then never installs for that quit, even if it finishes during shutdown, and no new automatic download starts after quit begins.
- Debian installation can ask for system authorization through PolicyKit; canceling authorization stops the install, not the quit.
- The sidebar update row appears only when a supported installed build has an applicable update, so its absence in the unpackaged run is expected.
