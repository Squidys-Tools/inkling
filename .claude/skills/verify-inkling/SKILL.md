---
name: verify-inkling
description: Drive the real inkling Electron desktop app as a user would, through the app's own command, control and state API, on a throwaway seeded library under the worktree's .dev/, and prove a feature with pictures plus read-only database rows. Runs paint offscreen: no window, focus, pointer or keyboard is taken, so several run at once beside a person at the same computer. Use for any change the user can see or operate, including visual-only ones (layout, styling, card treatment, controls) that no feature file names, and for flows such as capture, note editing, search, Spaces or the Trash. Needs launch, doctor, drive, evidence and cleanup.
---

# verify-inkling

Launches `bun run dev:app`'s app (build + Electron) against a scratch library, drives it through the app's own API (the commands, named controls and window state of the loopback receiver), and records evidence. Start at [features/README.md](features/README.md) and drive one feature per run. If no feature file covers the surface you changed, drive that surface with the same launch, drive, evidence and cleanup steps, and record its entry point in `PROOF.md` where a feature ID would go. Runs on Windows 11 and Linux, with or without a display; macOS remains untested.

Someone is using this computer. A run paints its window offscreen and never shows it, and everything the app would do on the desktop goes to a stand-in that `state` reports: a page or folder it would open, a native file or folder picker, a native question, the clipboard, and the screen that Add → Screen freezes. `tools/smoke/offscreen.ts` holds this in CI: on Windows it drives three runs at once and fails if a window appears or if the foreground window, pointer, keyboard or clipboard is touched.

## Rules

- All verification-only state lives under `<worktree>/.dev/` (libraries, logs). Evidence lives in `<worktree>/.artifacts/verify-inkling/<run>/`, outside `.dev`. Never put evidence under `.dev`.
- Never use computer use, OS accessibility, simulated OS input or an OS screenshot, on this app or on anything else on the screen. They take the pointer and keyboard from the person, and one agent at a time can use them. If the API cannot do what a person can, that is the bug (AGENTS.md, rule 6): add the command, control id or stand-in, or report the gap.
- `launch --show` opens a real window for the person to look at. Use it when they asked to see the app, or when a picture or video cannot show them what matters; say what to look at. It leaves their focus alone, even while you drive it, but it does cover part of their screen, and in it nothing is a stand-in: leave file pickers, copying, Add → Screen and the AI tools switches to them. Test in an offscreen run, and clean the shown one up once they have looked.
- Never drive an app you did not launch with `launch`: other inkling windows (the user's, other worktrees') are also `electron.exe`. `cleanup` never touches `.dev-library/` (the plain `dev:app` library); the worktree's settle action does delete it, with the other generated scratch.
- Never kill by process name or path pattern. The helpers stop only the pids `launch` recorded, after confirming each pid's command line still names our `.dev` path.
- Name the route in the report: `openMenu`, `navigate` and `newSpace` prove the menu, page or form, not the right-click, card click or `+` button that reaches it; `choose` and `answer` skip clicking the menu item or confirm button; `click` and `select` prove the control's own handler, not that a pointer could hit it (check with `snap`); a shortcut command proves the command, not its key, which `press` proves.
- A bare-key shortcut (`n`, `?`, `/`) is dropped as typing while an editable field has focus (`ignoreInputs`): check `state.focus` first.
- What cannot be reached (drag and drop, wheel) is listed in `features/README.md`; report it as unverified. Before calling a path unreachable, check whether the app has its own intake for it: the deep link and the extension receiver are driven without the GUI.
- The scratch library is seeded, not captured. `seedLibrary` (`tools/dev/seeded-library.ts`) writes `items` rows straight into SQLite: no ingestion, no OCR text, no `item_embeddings` or `item_colors`, and one failed thumbnail job. Its FTS row comes from a trigger, so text search works on it, and the `image_palette` backfill fills `item_colors` for the seed images in the first minutes after launch (pure pixel work, no model — color-word search needs that drain, not a capture). A claim that depends on the pipeline (OCR, embeddings, enrichment, job states) needs a real capture through an entry point, and the proof must name that entry point. Put fixtures in through the seed before `launch`. Never write to the scratch library while the app runs: the library service owns the SQLite file.

## Operational requirement: settle cleanup (T3)

`t3.json` has an action "Clean up worktree" (`bun tools/repo/clean-worktree.ts`) with `runOnSettle: true`. It removes what this worktree generated: the `.dev/` verification state (its recorded processes stop first, and their logs are kept in `.artifacts/`), `.dev-library/` (the plain `dev:app` library, so data typed into it is lost), `dist/`, and every `node_modules` (root, `extension/`, `apps/*`, `packages/*`, `tools/*`). It keeps source, git state and `.artifacts/`. It refuses and deletes nothing while a process this worktree did not record still references `.dev`, or while an Electron app from this worktree still runs. T3 runs `runOnSettle` actions only for threads with their own worktree (main-checkout threads skip them), **and actions in `t3.json` only take effect after they are imported into the project's Settings > Actions**. Import "Clean up worktree" and remove any older settle action; until then nothing cleans up on settle, so tell the user. Settling closes a running app, so anything you still need from a run must already be in `.artifacts/`. A later run needs the dependency install again (Prerequisites). Stop any dev server you started in this worktree (`bun run dev`, `dev:site`) first: a file it holds open can stop the deletion partway and leave `node_modules` half removed.

## Prerequisites

- Bun per `.bun-version` (`bun tools/repo/check-bun-version.ts`), `bun install` done, `node_modules/electron/dist` present (the first launch downloads it).
- No display, unlocked session or other tool is needed.

## Launch

```sh
bun .claude/skills/verify-inkling/scripts/instance.ts launch            # seeded demo library (99 active items, 9 Spaces, 8 in the Trash)
bun .claude/skills/verify-inkling/scripts/instance.ts launch --empty    # empty library: opens on Welcome, no seed
bun .claude/skills/verify-inkling/scripts/instance.ts launch --screenshots   # seeded, watching the run's scratch screenshots folder
bun .claude/skills/verify-inkling/scripts/instance.ts launch --pdf          # seeded, with a generated three-page PDF attached to item 10
bun .claude/skills/verify-inkling/scripts/instance.ts launch --inbox "inbox startup probe"   # seeded, with one inbox note before startup
bun .claude/skills/verify-inkling/scripts/instance.ts launch --skip-build   # reuse dist/ when you know it is current, or to run beside a live run
bun .claude/skills/verify-inkling/scripts/instance.ts launch --link "inkling://capture?url=https://example.com/"   # the app saves the link at startup
```

Several runs can be live at once. In separate worktrees they never meet. In one worktree they share `dist/`: the first `launch` builds, the ones beside it need `--skip-build`, and a new build waits until they are cleaned up. With more than one live, set `INKLING_RUN` to the `runId` your `launch` printed; without it a command refuses rather than guess.

`launch --installer --show [--fail]` opens the Windows setup window, on a test-identity installer that installs under `.dev` and never touches the user's install. It is the one surface with no API yet, so a person clicks through it; see [features/installer.md](features/installer.md). `progress` reports its bar's pacing.

`--link` passes a plain `inkling://capture?url=...` value to Electron as a launch argument, so it needs no OS registration. Other values are refused. `--pdf` attaches the harness's generated three-page PDF to seed item `10` before launch (see [features/pdf-viewer.md](features/pdf-viewer.md)); `--inbox` writes one companion-inbox note intent before launch (see [features/capture-inbox.md](features/capture-inbox.md)).

(All commands below take the same `bun .claude/skills/verify-inkling/scripts/instance.ts` prefix.) Run from inside the worktree.

It clears the runs that are no longer alive, creates `.dev/verify-inkling/<run>/library`, seeds it with `seedLibrary` from `tools/dev/seeded-library.ts` (the same seed `dev:app` uses; it marks onboarding complete), backfills the seed rows' schema-14 note/quote content fingerprints, runs `bun run build:app`, then starts `bun tools/dev/dev-app.ts --user-data-dir=<run>/library --offscreen` detached. Ready means: Electron main found, and the app's own driver answers `state` and `snap`. It prints a JSON object with `runId`, `route` (`/`, or `/welcome` with `--empty`), `library`, `evidenceDir` and pids. Launch progress lines go to stderr, so stdout is the JSON object alone. About 7 s, or 2 s with `--skip-build`. Logs: `.dev/verify-inkling/<run>/build.log`, `electron.log`.

`--empty` opens on the Welcome screen, which marks onboarding complete in the scratch library; leave it once (`$I command click control=welcome-start-empty`, then read `state` until `route` is `/`) to reach an empty Everything.

## Doctor

Read-only. Run it first whenever anything looks off:

```sh
bun .claude/skills/verify-inkling/scripts/instance.ts doctor
```

No line may be FAIL (exit 0): launcher pid alive and owning our `.dev` path, Electron main pid alive and owning it, library opens read-only with an item count, `dist/desktop` built (shows when), and the app's driver answers `state` (shows the route). FAIL means relaunch (`cleanup`, then `launch`); a driver that never answers after a relaunch is a harness gap, since the receiver has moved, not a reason to report the app undriveable.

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
$I command addFile                        # opens the file picker: `state.desktop.picker` names it
$I command pick path=/abs/file.pdf        # gives the open file or folder picker a path; `answer confirm=false` cancels it
$I command setClipboard text=https://example.com/   # fills the run's own clipboard, for `press key=v mod=true` to paste
$I snap 01-settings                       # the window's pixels from Electron's capturePage
$I record 02-search                       # starts a video of the window: MP4, 30 frames a second, three minutes at most
$I record --stop                          # ends it and prints its path
$I capture https://example.org/          # POSTs to the extension receiver with this run's token, no GUI (features/capture-extension.md)
```

- `state.desktop` is what the run did in place of the desktop: `picker` (the title of the open file or folder picker, or null), `opened` (every page, file and folder it would have opened, oldest first) and `clipboard` (text it copied, or an image's type and size). A native question, such as connecting the browser extension, shows as `state.confirm`. Ctrl+C, Ctrl+X and Ctrl+V use this clipboard, never the person's.
- The window never minimizes or maximizes, and nobody's pointer hovers it.
- A 202 means the window was handed the action, not that it landed: read `state` until it settles (a closing dialog animates out), and until `focus` is the field you expect before `type` or `press`, since text typed earlier is lost. Read `toasts` as "includes", since earlier toasts can still be on screen. For a control with a short lifetime, such as a toast Undo, start `click-await` immediately after causing it; a chain of separate `$I` processes can outlast the control on Windows.
- While any dialog is open, the settings sheet included, every shortcut command and `navigate`, `newSpace` and `openMenu` are declined; `back` and `forward` still run under the settings sheet (`back` closes it). `choose`, `answer`, `click`, `select`, `type` and `press` are never declined: `state.controls` lists only what a person could reach (nothing under `inert`, `hidden`, `aria-hidden` or a closed `<details>`), so an open dialog already scopes `click` and `select`. It does not check `pointer-events`.
- `openMenu` on a card in the library builds its menu after two lookups: read `state.menu` until it is non-null before `choose`, since a `choose` with no menu open does nothing.
- `state.cards` lists the reachable cards of the virtualized grid, not the library: count items with `db`.
- A control id is stable and never shown; `state.controls` is the authority for what is reachable now. Frequent ids are `add-tile` (Everything's note and link field: click it, then `type`); `add` and `add-note`/`add-quote`/`add-file`/`add-screenshot`; `clear-search` and `save-as-space`; the item view's `rename`, `edit-note`, `open-pdf`, `read`, `keep-in-space`, `open-original`, `show-in-folder`, `archive`, `restore`, `delete`, `section-info`/`section-similar` and `close-item`; the reader's `close-reader`, `typeface` and `text-size-smaller`/`text-size-larger`; settings `settings-<section>`, `close-settings` and panel actions such as `show-welcome`, `show-licenses`, `licenses-back`, `web-access`, `remote-access`, `add-auto-import-folder` and `remove-auto-import-folder-<index>`; the welcome's `welcome-add-samples`/`welcome-start-empty`; Everything's `remove-samples` while samples are left; a toast's `toast-<id>` (its Undo) and `dismiss-<id>`; and a segmented setting's own name. A `click` or `select` that matches no reachable, enabled control, or two of them, or an option the control lacks, does nothing: read `state` for the effect.

## Evidence

Per run, in `.artifacts/verify-inkling/<run>/` (gitignored; cleanup and settle never delete it). This is where the run's logs end up too:

```sh
$I snap 01-before          # PNG of the window's pixels from capturePage -> prints the path
$I db "SELECT kind, title, body, archived FROM items ORDER BY created_at DESC LIMIT 1"   # read-only SQLite
```

A proof shows (1) state before, (2) each user action with the command that did it, (3) the visible result, (4) the stored side effect from `db`, (5) any unexpected `error` envelopes. Write the sequence into `PROOF.md` beside the screenshots. A card without a row, or a row without a card, is not a pass. `db` opens the scratch `library.sqlite3` read-only; it can only be our library. Never write to it, never open the user's real library.

A change the user can see or operate is not done until a run here proves it and its screenshot is in your report, or a video when the change moves: an animation, a transition, a flow of several steps. Attach the file itself, since the person cannot open a path in your worktree. Look at a picture before you send it, and pause between a video's steps so a person can follow. Run it yourself after integrating a subagent's work, even when the subagent reports success. If it cannot run, say so in the report.

## Cleanup

Run after every run, including failed ones and before you finish:

```sh
bun .claude/skills/verify-inkling/scripts/instance.ts cleanup         # this run, leaving the worktree's other runs alone
bun .claude/skills/verify-inkling/scripts/instance.ts cleanup --all   # every run in this worktree: only when all of them are yours
```

It stops the recorded pids (graceful `taskkill /T`, then `/F /T` after 4 s; only pids from `run.json` whose command line still names our `.dev`), uninstalls an installer run's test install (refusing if its registry entry survives), waits up to 15 s for the app's children and its library service to leave, then deletes the run's directory, and `.dev` itself after the last run. If something unrecorded still references what it would delete it refuses and lists the pids: close those yourself. Afterwards confirm: the run's directory gone, `ls .artifacts/verify-inkling/<run>/` still lists your evidence, other inkling windows untouched. Idempotent: with no `.dev` it says so and exits 0.

The settle action (`tools/repo/clean-worktree.ts`, see the operational requirement above) does this same `.dev` cleanup, then removes `.dev-library/`, `dist/` and the `node_modules` folders. Both refuse unless run with cwd inside this worktree, and operate only on the exact `<worktree>/.dev` (refused if it is a symlink).

## Helpers

| Script | What |
|---|---|
| `scripts/instance.ts` | `launch [--show] [--empty] [--skip-build] [--screenshots] [--pdf] [--inbox <note text>] [--link <inkling:// link>]`, `launch --installer --show [--fail]`, `progress`, `doctor`, `click-await control=<id>` / `click-await control-prefix=<prefix>`, `command <name> [field=value ...]`, `state`, `snap <name>`, `record <name>`, `record --stop`, `db "<SELECT>"`, `capture <url>`, `drop-inbox note <text> [source]`, `drop-inbox fixture <fixture file name>`, `import-inbox`, `inbox-files`, `screenshot-folder`, `drop-screenshot <source-path|probe> [file name]`, `cleanup [--all]` |
| `scripts/web-access-probe.ts` | Probes the live run's loopback web access host without printing its pairing token: auth, Origin, page, asset and WebSocket gates |
| `scripts/library-rpc.ts` | `import-links <input.json>` / `last-link-import` / `undo-link-import <batch>` — calls the live run's library through the paired loopback web RPC (Web access must be on), for the named library APIs no window control reaches; see [features/link-import.md](features/link-import.md) |
| `scripts/clean-dev.ts` | Library, no CLI: stop the run's recorded processes, keep their logs, delete `.dev`; shared guards and process logic for `cleanup` and the settle action |
| `../../../tools/repo/clean-worktree.ts` | The worktree settle action (`Clean up worktree` in `t3.json`): the `.dev` cleanup, then `.dev-library/`, `dist/` and every `node_modules` |

Run with bun (they import `tools/dev/seeded-library.ts` and use `bun:sqlite`). Seed is the source for expected counts; if `seed-data.ts` changes, update the numbers in the feature files.

## Keeping the map current

When a control's accessible name or flow changes, update its file in `features/`. A Status line says on which systems a feature was driven and what a drive leaves out, never when: the last pass is dated once, in [features/README.md](features/README.md). `/maintain-verification-skill` is the loop for keeping the map honest.
