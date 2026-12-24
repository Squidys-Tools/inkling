---
name: verify-inkling
description: Drive the real inkling Electron desktop app as a user would (through the app's own command, control and state API, agent-desktop only for what that cannot reach, no CDP) on a throwaway seeded library under the worktree's .dev/, and prove a feature with screenshots plus read-only database rows. Use for any change the user can see or operate, including visual-only ones (layout, styling, card treatment, controls) that no feature file names, and for flows such as capture, note editing, search, Spaces or the Trash. Needs launch, doctor, drive, evidence and cleanup.
---

# verify-inkling

Launches `bun run dev:app`'s app (build + Electron) against a scratch library, drives it through the app's own API (the commands, named controls and window state of the loopback receiver), with the `agent-desktop` CLI only for what that cannot reach, and records evidence. Start at [features/README.md](features/README.md) and drive one feature per run. If no feature file covers the surface you changed, drive that surface with the same launch, drive, evidence and cleanup steps, and record its entry point in `PROOF.md` where a feature ID would go. Proven on Windows 11 and on Linux, including a headless container with no agent-desktop; macOS remains untested.

## Rules

- All verification-only state lives under `<worktree>/.dev/` (library, agent-desktop state, logs). Evidence lives in `<worktree>/.artifacts/verify-inkling/<run>/`, outside `.dev`. Never put evidence under `.dev`.
- One instance per worktree. Cleanup deletes the whole `.dev`, so a second concurrent run would lose its state. `launch` refuses while one is live.
- Never drive an app you did not launch with `launch`: other inkling windows (the user's, other worktrees') are also `electron.exe`. `cleanup` never touches `.dev-library/` (the plain `dev:app` library); the worktree's settle action does delete it, with the other generated scratch.
- Never kill by process name or path pattern. The helpers stop only the pids `launch` recorded, after confirming each pid's command line still names our `.dev` path.
- Act with the app's API: `$I command <name> [field=value ...]` acts, `$I state` reads what the window shows, `$I snap <name>` records it, `$I capture` captures, and `$I command click control=<id>` or `select` works a button, picker or radio group by the id `state.controls` lists. Use agent-desktop only for what has no command or control id (below), and SendKeys only to prove a key binding itself. Name the route in the report: `openMenu`, `navigate` and `newSpace` prove the menu, page or form, not the right-click, card click or `+` button that reaches it; `choose` and `answer` skip clicking the menu item or confirm button; `click` and `select` prove the control's own handler, not that a pointer could hit it (check with `snap`); a shortcut command proves the command, not its key. Never add `--headed` (physical cursor and keyboard, takes the user's focus) without the user's say-so.
- A bare-key shortcut (`n`, `?`, `/`) is dropped as typing while an editable field has focus (`ignoreInputs`): check `state.focus` first. `set-value` is an accessibility ValuePattern write, not keystrokes; say so in the report when you use it.
- What cannot be reached (file pickers, paste, drag and drop) is listed in `features/README.md`; report it as unverified. Before calling a path unreachable, check whether the app has its own intake for it: the deep link and the extension receiver are driven without the GUI.
- The scratch library is seeded, not captured. `seedLibrary` (`tools/dev/seeded-library.ts`) writes `items` rows straight into SQLite: no ingestion, no OCR text, no `item_embeddings` or `item_colors`, and one failed thumbnail job. Its FTS row comes from a trigger, so text search works on it, and the `image_palette` backfill fills `item_colors` for the seed images in the first minutes after launch (pure pixel work, no model — color-word search needs that drain, not a capture). A claim that depends on the pipeline (OCR, embeddings, enrichment, job states) needs a real capture through an entry point, and the proof must name that entry point. Put fixtures in through the seed before `launch`. Never write to the scratch library while the app runs: the library service owns the SQLite file.

## Operational requirement: settle cleanup (T3)

`t3.json` has an action "Clean up worktree" (`bun tools/repo/clean-worktree.ts`) with `runOnSettle: true`. It removes what this worktree generated: the `.dev/` verification state (its recorded processes stop first, and their logs are kept in `.artifacts/`), `.dev-library/` (the plain `dev:app` library, so data typed into it is lost), `dist/`, and every `node_modules` (root, `extension/`, `apps/*`, `packages/*`, `tools/*`). It keeps source, git state and `.artifacts/`. It refuses and deletes nothing while a process this worktree did not record still references `.dev`, or while an Electron app from this worktree still runs. T3 runs `runOnSettle` actions only for threads with their own worktree (main-checkout threads skip them), **and actions in `t3.json` only take effect after they are imported into the project's Settings > Actions**. Import "Clean up worktree" and remove any older settle action; until then nothing cleans up on settle, so tell the user. Settling closes a running app, so anything you still need from a run must already be in `.artifacts/`. A later run needs the dependency install again (Prerequisites). Stop any dev server you started in this worktree (`bun run dev`, `dev:site`) first: a file it holds open can stop the deletion partway and leave `node_modules` half removed.

## Prerequisites

- Bun per `.bun-version` (`bun tools/repo/check-bun-version.ts`), `bun install` done, `node_modules/electron/dist` present (the first launch downloads it).
- A display. On a desktop, an interactive, unlocked session: the app window may be behind others but not minimized (minimized windows are not drivable). On Linux with none, start one that outlives `launch` and point every command at it: `Xvfb :99 -screen 0 1600x1000x24 &`, then `export DISPLAY=:99`.
- Optional: `agent-desktop` on PATH, for the few surfaces listed under "What still needs agent-desktop" (`agent-desktop --version`; verified with 1.1.0 — do not take 1.2.0: headless it reads popup menuitems as offscreen and `press` demands OS-focus the window never has). A missing agent-desktop is no reason to skip a run: `launch`, `doctor`, `command`, `state`, `snap`, `db` and `capture` never use it. Report only the steps that need it as not driven.

## Launch

```sh
bun .claude/skills/verify-inkling/scripts/instance.ts launch            # seeded demo library (99 active items, 9 Spaces, 8 in the Trash)
bun .claude/skills/verify-inkling/scripts/instance.ts launch --empty    # empty library: opens on Welcome, no seed
bun .claude/skills/verify-inkling/scripts/instance.ts launch --screenshots   # seeded, watching the run's scratch screenshots folder
bun .claude/skills/verify-inkling/scripts/instance.ts launch --pdf          # seeded, with a generated three-page PDF attached to item 10
bun .claude/skills/verify-inkling/scripts/instance.ts launch --inbox "inbox startup probe"   # seeded, with one inbox note before startup
bun .claude/skills/verify-inkling/scripts/instance.ts launch --skip-build   # reuse dist/ when you know it is current
bun .claude/skills/verify-inkling/scripts/instance.ts launch --link "inkling://capture?url=https://example.com/"   # the app saves the link at startup
```

`launch --installer [--fail]` opens the Windows setup window instead of the app, on a test-identity installer that installs under `.dev` and never touches the user's install; see [features/installer.md](features/installer.md). `progress` reports its bar's pacing.

`--link` passes a plain `inkling://capture?url=...` value to Electron as a launch argument, so it needs no OS registration. Other values are refused. `--pdf` attaches the harness's generated three-page PDF to seed item `10` before launch (see [features/pdf-viewer.md](features/pdf-viewer.md)); `--inbox` writes one companion-inbox note intent before launch (see [features/capture-inbox.md](features/capture-inbox.md)).

(All commands below take the same `bun .claude/skills/verify-inkling/scripts/instance.ts` prefix.) Run from inside the worktree.

It clears stale `.dev`, creates `.dev/verify-inkling/<run>/{library,agent-desktop}`, seeds the library with `seedLibrary` from `tools/dev/seeded-library.ts` (the same seed `dev:app` uses; it marks onboarding complete), backfills the seed rows' schema-14 note/quote content fingerprints before launch, runs `bun run build:app` (about 10 s warm), then starts `bun tools/dev/dev-app.ts --user-data-dir=<run>/library` detached (this is `dev:app` with an explicit, un-seeded data dir that we seeded ourselves). Ready means: Electron main found, and the app's own driver answers `state` and `snap`. It prints a JSON object with `route` (`/`, or `/welcome` with `--empty`), `library`, `evidenceDir`, pids, and `windowId` when agent-desktop sees the window. Launch progress lines go to stderr, so stdout is the JSON object alone. About 10 s total. Logs: `.dev/verify-inkling/<run>/build.log`, `electron.log`. Cleanup copies both into the run's evidence folder before it deletes `.dev`, failed launches included.

`--empty` opens on the Welcome screen, which marks onboarding complete in the scratch library; leave it once (`$I command click control=welcome-start-empty`, then read `state` until `route` is `/`) to reach an empty Everything.

## Doctor

Read-only. Run it first whenever anything looks off:

```sh
bun .claude/skills/verify-inkling/scripts/instance.ts doctor
```

No line may be FAIL (exit 0): launcher pid alive and owning our `.dev` path, Electron main pid alive and owning it, library opens read-only with an item count, `dist/desktop` built (shows when), the app's driver answers `state` (shows the route), and, where agent-desktop sees the window, that it still does. SKIP means only the agent-desktop steps are out of reach. FAIL means relaunch (`cleanup`, then `launch`); a driver that never answers after a relaunch is a harness gap, since the receiver has moved, not a reason to report the app undriveable.

## Drive

Drive through the app's own API: it acts by name and reads the app's state, not the accessibility tree.

```sh
# Git Bash on Windows rewrites a route value that starts with `/` to a Windows path;
# this opt-out keeps `to=/item/12` intact and is harmless in other POSIX shells.
export MSYS2_ARG_CONV_EXCL='*'
I="bun .claude/skills/verify-inkling/scripts/instance.ts"
$I command openSettings                  # runs a command from packages/contracts/src/shortcuts.ts through the receiver (202 = handed to the window)
$I command navigate to=/item/12           # any route: /space/<id>, /trash, /item/<id>/read, /item/<id>/write, /?settings=library
$I command openMenu item=12               # the card's right-click menu (space=<id> for a Space row); the target must be reachable
$I command choose id=archive              # picks an item of the open menu by the id `state` lists
$I command answer confirm=true            # settles the open confirm dialog (false cancels)
$I command newSpace                       # opens the new-Space form with its name field focused
$I command click control=archive          # clicks a named control: a press, then a click, so menus that open on mousedown (Add) open too
$I click-await control-prefix=toast-archive-many:   # polls `state` inside one process and clicks the one enabled match as soon as a short-lived control appears; refuses ambiguity
$I command select control=typeface value=bookplate   # sets a <select> or a radio group (appearance-card-size value=large) as a person choosing it would
$I command type 'text=Verify Smart'       # inserts text into the focused field as real input
$I command press key=Enter mod=true       # a real key press to the focused element: one printable ASCII character (use `type` for other text), or a KeyboardEvent.key name (Enter, Tab, Escape, Backspace, Delete, Insert, Home, End, PageUp, PageDown, Arrow*, F1–F24; others get 422), mod = Ctrl/Cmd, plus shift/alt
$I state                                  # what the window shows, from the app: route, open dialogs by name, focus {role, name}, reachable card ids, the open menu {label, items: [{id, label, enabled}]}, the open confirm {message, detail, confirmLabel}, toast titles, and the reachable named controls [{id, label, enabled, value?, options?}]
$I snap 01-settings                       # the window's pixels from Electron's capturePage: no raising, focus or OS capture
$I capture https://example.org/          # POSTs to the extension receiver with this run's token, no GUI (features/capture-extension.md)
```

- `type` and `press` focus the page first, since Chromium drops input to an unfocused one, and that raises the window and takes the keyboard: run them on the instabox box, or on the user's desktop only with their OK, as with `--headed`.
- A 202 means the window was handed the action, not that it landed: read `state` until it settles (a closing dialog animates out), and until `focus` is the field you expect before `type` or `press`, since text typed earlier is lost. Read `toasts` as "includes", since earlier toasts can still be on screen. For a control with a short lifetime, such as a toast Undo, start `click-await` immediately after causing it; a chain of separate `$I` processes can outlast the control on Windows.
- While any dialog is open, the settings sheet included, every shortcut command and `navigate`, `newSpace` and `openMenu` are declined; `back` and `forward` still run under the settings sheet (`back` closes it). `choose`, `answer`, `click`, `select`, `type` and `press` are never declined: `state.controls` lists only what a person could reach (nothing under `inert`, `hidden`, `aria-hidden` or a closed `<details>`), so an open dialog already scopes `click` and `select`. It does not check `pointer-events`.
- `openMenu` on a card in the library builds its menu after two lookups: read `state.menu` until it is non-null before `choose`, since a `choose` with no menu open does nothing.
- `state.cards` lists the reachable cards of the virtualized grid, not the library: count items with `db`.
- A control id is stable and never shown; `state.controls` is the authority for what is reachable now. Frequent ids are `add-tile` (Everything's note and link field: click it, then `type`); `add` and `add-note`/`add-quote`/`add-file`/`add-screenshot`; `clear-search` and `save-as-space`; the item view's `rename`, `edit-note`, `open-pdf`, `read`, `keep-in-space`, `open-original`, `show-in-folder`, `archive`, `restore`, `delete`, `section-info`/`section-similar` and `close-item`; the reader's `close-reader`, `typeface` and `text-size-smaller`/`text-size-larger`; settings `settings-<section>`, `close-settings` and panel actions such as `show-welcome`, `show-licenses`, `licenses-back`, `web-access`, `remote-access`, `add-auto-import-folder` and `remove-auto-import-folder-<index>`; the welcome's `welcome-add-samples`/`welcome-start-empty`; Everything's `remove-samples` while samples are left; a toast's `toast-<id>` (its Undo) and `dismiss-<id>`; and a segmented setting's own name. A `click` or `select` that matches no reachable, enabled control, or two of them, or an option the control lacks, does nothing: read `state` for the effect.

### What still needs agent-desktop

A few surfaces have no command or control id: the rows of the Licenses panel, the Windows setup window ([features/installer.md](features/installer.md)), the extension's pairing question, the text clipboard, and native file pickers (unreachable either way). Reach those through the accessibility tree with `agent-desktop`, which the helper runs with `AGENT_DESKTOP_HOME` under `.dev`; `{window}` expands to our app's window id. Each feature file says which steps need it.

```sh
$I ref textbox "Search your library"     # one fresh ref for an exact role + accessible name; fails on 0 or 2+ matches
$I ad set-value "$($I ref textbox 'Search your library')" 'kyoto'   # also click '<ref>' and expand '<ref>'
$I tree                                   # flat list: ref role "name" value [actions]; `--surface menu` while a menu is open
$I ad press ctrl+k --window-id '{window}' # a key combo to our window without focus (delivered_unverified: check the effect)
$I press ctrl+comma                       # SendKeys fallback for punctuation combos `ad press` cannot name; only to prove a binding itself
```

- Refs are valid for one snapshot: re-resolve after every UI change. `--contains` matches part of a name (`ref link Everything --contains`); `--in <ref>` searches inside an element. Quote refs in PowerShell (`'@s…:e1'`): a bare `@token` is the splatting operator.
- A snapshot can fail with `os error 1175` and `retry: safe`: `ref` and `tree` retry a few times, so re-run the command, and read `db` or `state` before repeating an action that may have gone through. Never repeat an action whose `disposition.retry` is `unsafe`. With several `electron.exe` windows only the id from `$I window` is ours.

## Evidence

Per run, in `.artifacts/verify-inkling/<run>/` (gitignored; cleanup and settle never delete it). This is where the run's logs end up too:

```sh
$I snap 01-before          # PNG of the window's pixels from capturePage -> prints the path
$I shot 01-before-os       # agent-desktop's OS screenshot of the main window; a native dialog is another window: `$I windows`, then `$I ad screenshot --window-id <id> <file>`
$I db "SELECT kind, title, body, archived FROM items ORDER BY created_at DESC LIMIT 1"   # read-only SQLite
```

A proof shows (1) state before, (2) each user action with the command that did it, (3) the visible result, (4) the stored side effect from `db`, (5) any unexpected `error` envelopes. Write the sequence into `PROOF.md` beside the screenshots. A card without a row, or a row without a card, is not a pass. `db` opens the scratch `library.sqlite3` read-only; it can only be our library. Never write to it, never open the user's real library.

A change the user can see or operate is not done until a run here proves it and its screenshot is in your report. Run it yourself after integrating a subagent's work, even when the subagent reports success. If it cannot run, say so in the report.

## Cleanup

Run after every run, including failed ones and before you finish:

```sh
bun .claude/skills/verify-inkling/scripts/instance.ts cleanup
```

It stops the recorded pids (graceful `taskkill /T`, then `/F /T` after 4 s; only pids from `run.json` whose command line still names our `.dev`), uninstalls an installer run's test install (refusing if its registry entry survives), waits up to 15 s for the app's children and its library service to leave, then deletes the whole `.dev` directory. If something unrecorded still references `.dev` after that it refuses and lists the pids: close those yourself. Afterwards confirm: `.dev` gone, `ls .artifacts/verify-inkling/<run>/` still lists your evidence, other inkling windows untouched. Idempotent: with no `.dev` it says so and exits 0.

The settle action (`tools/repo/clean-worktree.ts`, see the operational requirement above) does this same `.dev` cleanup, then removes `.dev-library/`, `dist/` and the `node_modules` folders. Both refuse unless run with cwd inside this worktree, and operate only on the exact `<worktree>/.dev` (refused if it is a symlink).

## Helpers

| Script | What |
|---|---|
| `scripts/instance.ts` | `launch [--empty] [--skip-build] [--screenshots] [--pdf] [--inbox <note text>] [--link <inkling:// link>]`, `launch --installer [--fail]`, `progress`, `doctor`, `window`, `windows`, `ref <role> <name> [--contains] [--in <ref>]`, `tree [snapshot args]`, `ad <agent-desktop args>`, `press <combo>` (Windows SendKeys fallback for punctuation keys), `shot <name>`, `click-await control=<id>` / `click-await control-prefix=<prefix>`, `command <name> [field=value ...]`, `state`, `snap <name>`, `db "<SELECT>"`, `capture <url>`, `drop-inbox note <text> [source]`, `drop-inbox fixture <fixture file name>`, `import-inbox`, `inbox-files`, `screenshot-folder`, `drop-screenshot <source-path|probe> [file name]`, `cleanup` |
| `scripts/web-access-probe.ts` | Probes the live run's loopback web access host without printing its pairing token: auth, Origin, page, asset and WebSocket gates |
| `scripts/library-rpc.ts` | `import-links <input.json>` / `last-link-import` / `undo-link-import <batch>` — calls the live run's library through the paired loopback web RPC (Web access must be on), for the named library APIs no window control reaches; see [features/link-import.md](features/link-import.md) |
| `scripts/clean-dev.ts` | Library, no CLI: stop the run's recorded processes, keep their logs, delete `.dev`; shared guards and process logic for `cleanup` and the settle action |
| `../../../tools/repo/clean-worktree.ts` | The worktree settle action (`Clean up worktree` in `t3.json`): the `.dev` cleanup, then `.dev-library/`, `dist/` and every `node_modules` |

Run with bun (they import `tools/dev/seeded-library.ts` and use `bun:sqlite`). Seed is the source for expected counts; if `seed-data.ts` changes, update the numbers in the feature files.

## Keeping the map current

When a control's accessible name or flow changes, update its file in `features/`. A Status line says on which systems a feature was driven and what a drive leaves out, never when: the last pass is dated once, in [features/README.md](features/README.md). `/maintain-verification-skill` is the loop for keeping the map honest.
