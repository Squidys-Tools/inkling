# Settings sheet

The `Settings` button or `Ctrl+,` opens a settings sheet over the current page (`?settings=<section>` in the URL): a rail of section buttons (General, Appearance, Storage & backups, Browser extension, Web access, Auto-import, Updates) beside the open section's panel. Status: **driven** on 2026-11-21 on the Linux box (open via `expand` and `Ctrl+,` via `ad press ctrl+comma`, rail and General/Appearance/Library/Browser extension panels, welcome replay, `Close settings`, Escape close) and 2026-11-30 on Windows (rail switching, Library panel, welcome replay, licenses panel, close both ways), and 2026-12-04 on Windows (all seven rail sections including Web access), and 2026-12-05 on the Linux box through named controls (rail, Grid columns, licenses and back, `Show again`, `Close settings`), and 2026-12-15 on Windows through named controls (every rail section, licenses/back/close, and the disabled development-build state of the update and background-capture controls). Setting mutations are proven in the feature files that own them — Appearance readback in [grid-zoom](./grid-zoom.md), Web access in [web-access](./web-access.md), Auto-import in [screenshot-autoimport](./screenshot-autoimport.md); update and background-capture mutation prerequisites are in [updates](./updates.md) and [capture-companion](./capture-companion.md).

## Sub-features

- `settings-open` sidebar `Settings` or `Ctrl+,` opens the sheet on General.
- `settings-sections` rail buttons switch the section panel (named `region "<Section>"` on Linux — Storage & backups opens `region "Storage & backups"`, and `Open source licenses` inside General opens `region "Open source licenses"` — the other rail labels match their regions); the selection is `aria-current="page"`.
- `settings-library-place` General leads with **Your library**: the item count, and in the desktop app the library folder's path with **Show in folder** (`show-library-folder`). The browser preview says nothing is saved there. **Storage & backups** (`show-backups`) opens that section (id `library`), which holds Export and Restore.
- `settings-welcome-replay` General > About inkling > `Show welcome` shows the welcome again (see [welcome](./welcome.md)).
- `settings-close` `Close settings` or Escape closes the sheet.

## How to get to it (user POV)

- Choose **Settings** in the sidebar or press **Ctrl+,**. Pick a section on the left; close with **Close settings** or Escape.

## Driving it through the app

- **Open.** `$I command openSettings` → `$I state` shows route `/?settings=general`, `dialogs: ["Settings"]`, focus `button "General"`. `$I snap <name>` for evidence.
- **Close.** `$I command back` → route `/`, no dialogs: the sheet is one history entry, and back runs under it (see Gotchas).
- **Sections.** `$I command click control=settings-<section>` (`general`, `appearance`, `library`, `extension`, `web`, `auto-import`, `updates`) → route `/?settings=<section>`. General's `Open source licenses` is `show-licenses` (route `?settings=licenses`), and its back button is `licenses-back`.
- **Panel controls.** `state.controls` lists the open panel's buttons and segmented settings with their `value` and `options`: `select control=appearance-card-size value=large` sets Card size, as do `appearance-theme` (`system`/`light`/`dark`), `appearance-contrast` (`system`/`standard`/`high`), `appearance-sidebar`, `appearance-window-controls-at-rest` and `auto-import` for theirs. Browser extension also exposes `test-extension`, `disconnect-browsers`, `companion-background` (`off`/`on`) and `companion-wake` (`wake`/`defer`). Updates exposes `update-channel` (`latest`/`nightly`), `automatic-updates` (`off`/`on`) and the conditional action controls `check-for-updates`, `download-update`, `cancel-download` and `install-update`.
- **Import from another app** (Library > Other apps, added 2026-12-18, not yet driven in the desktop app). `import-links` opens the file picker, which is unreachable; a dropped export is too. Its summary is the app's own confirm dialog, settled with `answer`, and the notice after an import carries Undo as `toast-link-import`. The Last import row's `undo-link-import` asks through the same dialog. A program imports through the `importLinks`, `lastLinkImport` and `undoLinkImport` calls.
- **Replay.** `click control=show-welcome` (About inkling's `Show welcome`) closes the sheet and lands on `/welcome`.
- **Close.** `click control=close-settings`, or `$I command back`.
- The licenses panel's filter and rows have no control id: they need agent-desktop below.

## Driving it with agent-desktop

Preconditions: any launched run.

- **Open.** `$I ad expand "$($I ref menubutton Settings)"` on Windows (the row is a plain `<button>` carrying `aria-expanded`, which Windows maps `menubutton`; on the Linux box it stays `button` — `ref` does NOT fall back between roles, it matches exactly, so pass the platform's role) or the `Ctrl+,` binding — `ad press` has no `,` key on Windows, so use the SendKeys fallback: `$I press ctrl+comma`. The sheet opens on General: `ref button <Section>` resolves on both platforms (on Windows each rail `<li>` also shows an `option` twin and the sheet exposes no `dialog`/`complementary`/`region` roles — those names are the Linux AT-SPI rendering, where the tree reads `dialog "Settings"`, `complementary "Settings sections"`, `region "<Section>"`). The signal that works everywhere is `?settings=` in the `document "inkling"` value. The General panel's About row carries `inkling <version>` with a `<channel> channel` description (Updates repeats the version in its hero), not the rail.
- **Close.** `$I ad press escape --window-id '{window}'`; the dialog leaves the tree.

## Gotchas

- The sheet is a modal dialog: while it is open the keyboard shortcut handler is suppressed. `useCommands.ts` special-cases `settings-sheet` so back/forward from the mouse side-buttons or menus can still close and reopen the sheet by history, but Base UI keeps keyboard `Alt+Left`/`Alt+Right` inside the sheet — proven 2026-11-20 on Windows and Linux: `ad press alt+Left` with it open left it open, same section. Don't diagnose other dead keys as broken either.
- `Open source licenses` is a card button inside the General panel, not a rail entry: opening it keeps `General` selected. Its accessible name includes its description on Windows (`Open source licenses The projects inkling is built on…`) — `ref button 'Open source licenses'` exact-matches nothing there; use `--contains`. Its panel's back button is also named `General`, twinning the rail's — `ref` reports 2 matches and a tree-read ref refuses the click (`AMBIGUOUS_TARGET`). Escape and reopen the sheet instead: it lands back on the General section. The controls `show-licenses` and `licenses-back` have neither problem. The licenses panel carries a search field filtering the project list.
- The section lives in the URL: opening pushes one history entry on General, switching sections replaces it, and closing goes back to the page — the sheet counts as a single history entry no matter how many sections you visit.
- The Appearance panel's contents differ by platform: on Windows and Linux custom chrome (`chrome.controls === "custom-right"`) **Advanced** holds `Window buttons`, a segmented control with `On hover`/`Always` — while macOS (system traffic lights) and the web preview show only `Grid columns` and `Pile and Trail pictures`, with no Advanced.
- Panel contents are mostly form controls and transfer actions. In an unpackaged development build the update controls are correctly disabled because updates need an installed release build with a configured feed, and the background-capture controls are correctly disabled because the companion needs an installed non-portable build; do not report either disabled state as a product failure. Mutate a control only where its owning feature file gives a proven drive.
