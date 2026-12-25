# Settings sheet

The `Settings` button or `Ctrl+,` opens a settings sheet over the current page (`?settings=<section>` in the URL): a rail of section buttons (General, Appearance, Storage & backups, Browser extension, Web access, Auto-import, Updates) beside the open section's panel. Status: **driven** on Linux and Windows. Setting mutations are proven in the feature files that own them — Appearance readback in [grid-zoom](./grid-zoom.md), Web access in [web-access](./web-access.md), Auto-import in [screenshot-autoimport](./screenshot-autoimport.md); update and background-capture mutation prerequisites are in [updates](./updates.md) and [keep-running](./keep-running.md).

## Sub-features

- `settings-open` sidebar `Settings` or `Ctrl+,` opens the sheet on General.
- `settings-sections` rail buttons switch the section panel (named `region "<Section>"` on Linux — Storage & backups opens `region "Storage & backups"`, and `Open source licenses` inside General opens `region "Open source licenses"` — the other rail labels match their regions); the selection is `aria-current="page"`.
- `settings-library-place` General leads with **Your library**: the item count, and in the desktop app the library folder's path with **Show in folder** (`show-library-folder`). The browser preview says nothing is saved there. **Storage & backups** (`show-backups`) opens that section (id `library`), which holds Export and Restore.
- `settings-welcome-replay` General > About inkling > `Show welcome` shows the welcome again (see [welcome](./welcome.md)).
- `settings-diagnostics` General's **Diagnostics** section has one **Log** row: **Copy report** copies a diagnostics report (the app's structured log lines: version, commit, system, launches, errors — never what the user saved or searched) to the clipboard and confirms in the row, and **Show folder** opens the library's `logs` folder in the OS file manager.
- `settings-close` `Close settings` or Escape closes the sheet.

## How to get to it (user POV)

- Choose **Settings** in the sidebar or press **Ctrl+,**. Pick a section on the left; close with **Close settings** or Escape.

## Driving it through the app

- **Open.** `$I command openSettings` → `$I state` shows route `/?settings=general`, `dialogs: ["Settings"]`, focus `button "General"`. `$I snap <name>` for evidence.
- **Close.** `$I command back` → route `/`, no dialogs: the sheet is one history entry, and back runs under it (see Gotchas).
- **Sections.** `$I command click control=settings-general` (or `settings-appearance`, `settings-library`, `settings-extension`, `settings-web`, `settings-auto-import`, `settings-updates`) → route `/?settings=<section>`. General's `Open source licenses` is `show-licenses` (route `?settings=licenses`), and its back button is `licenses-back`.
- **Panel controls.** `state.controls` lists the open panel's buttons and segmented settings with their `value` and `options`: `select control=appearance-card-size value=large` sets Card size, as do `appearance-theme` (`system`/`light`/`dark`), `appearance-contrast` (`system`/`standard`/`high`), `appearance-window-controls-at-rest` and `auto-import` for theirs. `appearance-sidebar` (`cover`/`strip`) sets Space pictures. Browser extension also exposes `test-extension`, `disconnect-browsers`, `keep-running` (`off`/`on`). Updates exposes `update-channel` (`latest`/`nightly`), `automatic-updates` (`off`/`on`) and the conditional action controls `check-for-updates`, `download-update`, `cancel-download` and `install-update`.
- **Import from another app** (Storage & backups > Other apps) is driven end to end — see [link-import](./link-import.md): `import-links` opens the native file picker, which is unreachable, so a program imports through the `importLinks`/`lastLinkImport`/`undoLinkImport` RPCs via `scripts/library-rpc.ts` with Web access on, and the undo confirm (`Remove <n> imported links?`) is driven through the Last import row's `undo-link-import`.
- **Replay.** `click control=show-welcome` (About inkling's `Show welcome`) closes the sheet and lands on `/welcome`.
- **Export a copy.** `click control=settings-library`, `click control=export-copy`, then `pick path=<scratch folder>`: it gains `inkling-export-<date>-<time>` with `library.sqlite3`, `assets` and `manifest.json`, and a toast reads `Library exported`. `answer confirm=false` cancels the picker and writes nothing.
- **Diagnostics.** On the General panel, `click control=copy-report` copies the diagnostics report: read it in `state.desktop.clipboard` and expect structured log lines opening with `inkling started` (version, commit, system) — the report is machine state, never library content, but still keep it out of committed evidence beyond a line or two. `click control=show-log-folder` opens `<library>/logs`: `state.desktop.opened` gains that path.
- **Close.** `click control=close-settings`, or `$I command back`.
- **Licenses.** On the licenses panel, `click control=license-search` focuses the search field for `type`; `click control=license-filter` opens the license menu, where `press key=ArrowDown` and `press key=Enter` tick a row and `clear-license-filter` then appears; a second click closes it. The notice rows have no control id.

## Gotchas

- The sheet is a modal dialog: while it is open the keyboard shortcut handler is suppressed. `useCommands.ts` special-cases `settings-sheet` so back/forward from the mouse side-buttons or menus can still close and reopen the sheet by history, but Base UI keeps keyboard `Alt+Left`/`Alt+Right` inside the sheet — `press key=ArrowLeft alt=true` with it open leaves it open, same section. Don't diagnose other dead keys as broken either.
- `Open source licenses` is a card button inside the General panel, not a rail entry: opening it keeps `General` selected. The licenses panel carries a search field filtering the project list.
- The section lives in the URL: opening pushes one history entry on General, switching sections replaces it, and closing goes back to the page — the sheet counts as a single history entry no matter how many sections you visit.
- The Appearance panel's contents differ by platform: on Windows and Linux custom chrome (`chrome.controls === "custom-right"`) **Advanced** (`appearance-advanced`) holds `Window buttons` (`appearance-window-controls-at-rest`, `On hover`/`Always`), while macOS (system traffic lights) and the web preview have no Advanced section. The panel's segmented settings are Theme (`appearance-theme`, `System`/`Light`/`Dark`), Contrast (`appearance-contrast`, `System`/`Standard`/`High`), Space pictures (`appearance-sidebar`, `One`/`Four` — values `cover`/`strip`) and Card size (`appearance-card-size`, `Small`/`Medium`/`Large`).
- Panel contents are mostly form controls and transfer actions. In an unpackaged development build the update controls are correctly disabled because updates need an installed release build with a configured feed, and the keep-running control is correctly disabled because it needs an installed non-portable build; do not report either disabled state as a product failure. Mutate a control only where its owning feature file gives a proven drive.
