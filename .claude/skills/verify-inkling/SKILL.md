---
name: verify-inkling
description: Drive the real inkling Electron desktop app as a user would (agent-desktop accessibility automation, no CDP) on a throwaway seeded library under the worktree's .dev/, and prove a feature with screenshots plus read-only database rows. Use for any change the user can see or operate, including visual-only ones (layout, styling, card treatment, controls) that no feature file names, and for flows such as capture, note editing, search, Spaces or archive. Needs launch, doctor, drive, evidence and cleanup on Windows.
---

# verify-inkling

Launches `bun run dev:app`'s app (build + Electron) against a scratch library, drives it through the OS accessibility tree with the `agent-desktop` CLI, and records evidence. Start at [features/README.md](features/README.md) and drive one feature per run. If no feature file covers the surface you changed, drive that surface with the same launch, drive, evidence and cleanup steps, and record its entry point in `PROOF.md` where a feature ID would go. Written and proven on Windows 11; macOS and Linux are untested (the helpers have untested POSIX branches).

## Rules

- All verification-only state lives under `<worktree>/.dev/` (library, agent-desktop state, logs). Evidence lives in `<worktree>/.artifacts/verify-inkling/<run>/`, outside `.dev`. Never put evidence under `.dev`.
- One instance per worktree. Cleanup deletes the whole `.dev`, so a second concurrent run would lose its state. `launch` refuses while one is live.
- Never drive an app you did not launch with `launch`: other inkling windows (the user's, other worktrees') are also `electron.exe`. `cleanup` never touches `.dev-library/` (the plain `dev:app` library); the worktree's settle action does delete it, with the other generated scratch.
- Never kill by process name or path pattern. The helpers stop only the pids `launch` recorded, after confirming each pid's command line still names our `.dev` path.
- Prefer the app's own API to the accessibility tree: `$I command <name> [field=value ...]` to act (shortcut commands, `navigate`, `newSpace`, `openMenu`/`choose`, `answer`, `type`, `press`), `$I state` to check what the window shows, `$I snap <name>` for evidence, `$I capture` for captures. Use agent-desktop only where the API has no call yet, and SendKeys only to prove a key binding itself.
- Drive through visible controls. `set-value` is an accessibility ValuePattern write on a text field, not an internal setter; say so in the report. Key combos use `ad press <combo> --window-id '{window}'` (headless, no focus change); for combos `ad press` cannot name (punctuation like `,` `/` `?` `\` `-` `=` `+`) use `$I press <combo>`, the SendKeys fallback. SendKeys types into the focused element, so for a bare-key shortcut (`n`, `?`, `/`) first move focus somewhere non-editable — click a nav link — or the app rightly drops it as typing (`ignoreInputs`); a stray search field can hold `??n` after a failed try, so clear it. Never add `--headed` (physical cursor/keyboard, takes the user's focus) without the user's say-so.
- What cannot be reached (file pickers, paste, drag and drop, card right-click) is listed in `features/README.md`; report it as unverified. Before calling a path unreachable, check whether the app has its own intake for it: the deep link and the extension receiver are driven without the GUI.
- The scratch library is seeded, not captured. `seedLibrary` (`tools/dev/seeded-library.ts`) writes `items` rows straight into SQLite: no ingestion, no OCR text, no `item_embeddings` or `item_colors`, and one failed thumbnail job. Its FTS row comes from a trigger, so text search works on it, and the `image_palette` backfill fills `item_colors` for the seed images in the first minutes after launch (pure pixel work, no model — color-word search needs that drain, not a capture). A claim that depends on the pipeline (OCR, embeddings, enrichment, job states) needs a real capture through an entry point, and the proof must name that entry point. Put fixtures in through the seed before `launch`. Never write to the scratch library while the app runs: the library utility process owns the SQLite file.

## Operational requirement: settle cleanup (T3)

`t3.json` has an action "Clean up worktree" (`bun tools/repo/clean-worktree.ts`) with `runOnSettle: true`. It removes what this worktree generated: the `.dev/` verification state (its recorded processes stop first, and their logs are kept in `.artifacts/`), `.dev-library/` (the plain `dev:app` library, so data typed into it is lost), `dist/`, and every `node_modules` (root, `extension/`, `apps/*`, `packages/*`, `tools/*`). It keeps source, git state and `.artifacts/`. It refuses and deletes nothing while a process this worktree did not record still references `.dev`, or while an Electron app from this worktree still runs. T3 runs `runOnSettle` actions only for threads with their own worktree (main-checkout threads skip them), **and actions in `t3.json` only take effect after they are imported into the project's Settings > Actions**. Import "Clean up worktree" and remove any older settle action; until then nothing cleans up on settle, so tell the user. Settling closes a running app, so anything you still need from a run must already be in `.artifacts/`. A later run needs the dependency install again (Prerequisites). Stop any dev server you started in this worktree (`bun run dev`, `dev:site`) first: a file it holds open can stop the deletion partway and leave `node_modules` half removed.

## Prerequisites

- Bun per `.bun-version` (`bun tools/repo/check-bun-version.ts`), `bun install` done, `node_modules/electron/dist` present. `agent-desktop` on PATH (`agent-desktop --version`; verified with 1.1.0 — do not take 1.2.0: headless it reads popup menuitems as offscreen and `press` demands OS-focus the window never has).
- An interactive, unlocked desktop session. The app window may be behind others but not minimized (minimized windows are not drivable).

## Launch

```sh
bun .claude/skills/verify-inkling/scripts/instance.ts launch            # seeded demo library (99 active items, 9 Spaces, 8 archived)
bun .claude/skills/verify-inkling/scripts/instance.ts launch --empty    # empty library: opens on Welcome, no seed
bun .claude/skills/verify-inkling/scripts/instance.ts launch --skip-build   # reuse dist/ when you know it is current
bun .claude/skills/verify-inkling/scripts/instance.ts launch --link "inkling://capture?url=https://example.com/"   # the app saves the link at startup
```

`launch --installer [--fail]` opens the Windows setup window instead of the app, on a test-identity installer that installs under `.dev` and never touches the user's install; see [features/installer.md](features/installer.md). `progress` reports its bar's pacing.

`--link` passes a plain `inkling://capture?url=...` value to Electron as a launch argument, so it needs no OS registration. Other values are refused.

(All commands below take the same `bun .claude/skills/verify-inkling/scripts/instance.ts` prefix.) Run from inside the worktree.

It clears stale `.dev`, creates `.dev/verify-inkling/<run>/{library,agent-desktop}`, seeds the library with `seedLibrary` from `tools/dev/seeded-library.ts` (the same seed `dev:app` uses; it marks onboarding complete), runs `bun run build:app` (about 10 s warm), then starts `bun tools/dev/dev-app.ts --user-data-dir=<run>/library` detached (this is `dev:app` with an explicit, un-seeded data dir that we seeded ourselves). Ready means: Electron main found, its window listed by `agent-desktop list-windows`, `library.sqlite3` present, and the window snapshot shows the sidebar link "Everything" (or "Skip" with `--empty`). It prints a JSON object with `windowId`, `library`, `evidenceDir`, pids. About 15 s total. Logs: `.dev/verify-inkling/<run>/build.log`, `electron.log`. Cleanup copies both into the run's evidence folder before it deletes `.dev`, failed launches included.

`--empty` opens on the Welcome screen; skip it once (`find --role button --name Skip`, `click`) to reach an empty Everything; that marks onboarding complete in the scratch library.

## Doctor

Read-only. Run it first whenever anything looks off:

```sh
bun .claude/skills/verify-inkling/scripts/instance.ts doctor
```

Every line must be PASS (exit 0): launcher pid alive and owning our `.dev` path, Electron main pid alive and owning it, library opens read-only with an item count, `dist/desktop` built (shows when), window found for our Electron pid, snapshot shows the ready marker. FAIL means relaunch (`cleanup`, then `launch`).

## Drive

The helper wraps `agent-desktop` with `AGENT_DESKTOP_HOME` pointed under `.dev` (so ref/snapshot state is isolated and removed by cleanup). `{window}` expands to our app's window id, resolved from `list-windows` by our Electron pid.

```sh
I="bun .claude/skills/verify-inkling/scripts/instance.ts"
$I tree                                   # flat list: ref role "name" value [actions]; prints the snapshot id
$I tree --surface menu                    # same, while a menu is open
$I ref button "Save to library"          # prints one fresh ref for an exact role + accessible name (retries only retry:safe errors)
$I ad click '@<snapshot>:e<N>'            # quote refs in PowerShell: a bare @token is the splatting operator
$I ad set-value '@<snapshot>:e<N>' 'text'
$I ad expand '@<snapshot>:e<N>'
$I window                                 # prints the main window id
$I windows                                # all our windows; a native dialog shows up as `other`
$I ad press ctrl+k --window-id '{window}' # key combo to our window, no focus change (result is delivered_unverified: check the effect)
$I press ctrl+comma                       # SendKeys fallback for combos `ad press` cannot name (`,`, `/`, `?`, `\`, `-`, `=`, `+`); activates our window by pid first
$I capture https://example.org/          # POSTs to the extension receiver with this run's token, no GUI (features/capture-extension.md)
$I command openSettings                  # runs a command from packages/contracts/src/shortcuts.ts through the receiver (202 = handed to the window)
$I command navigate to=/item/12           # any route: /space/<id>, /archive, /item/<id>/write, /?settings=library
$I command openMenu item=12               # the card's right-click menu (space=<id> for a Space row); the target must be reachable
$I command choose id=archive              # picks an item of the open menu by the id `state` lists
$I command answer confirm=true            # settles the open confirm dialog (false cancels)
$I command newSpace                       # opens the new-Space form with its name field focused
$I command type 'text=Verify Smart'       # inserts text into the focused field as real input
$I command press key=Enter mod=true       # a real key press to the focused element: one printable ASCII character (use `type` for other text), or a KeyboardEvent.key name (Enter, Tab, Escape, Backspace, Delete, Insert, Home, End, PageUp, PageDown, Arrow*, F1–F24; others get 422), mod = Ctrl/Cmd, plus shift/alt
$I state                                  # what the window shows, from the app: route, open dialogs by name, focus {role, name}, reachable card ids, the open menu {label, items: [{id, label, enabled}]}, the open confirm {message, detail, confirmLabel}, toast titles. 202 from `command` comes before the effect lands (a closing dialog animates out): read `state` again until it settles
$I snap 01-settings                       # the window's pixels from Electron's capturePage: no raising, focus or OS capture
```

- `type` and `press` focus the page first, since Chromium drops input to an unfocused one, and that raises the window and takes the keyboard: run them on the instabox box, or on the user's desktop only with their OK, as with `--headed`. A 202 means the window was handed the action, not that it landed, and text typed before a field takes focus is lost: read `state` until `focus` is the field you expect before `type` or `press`. Read `toasts` as "includes", since earlier toasts can still be on screen. `navigate`, `newSpace` and `openMenu` are declined while any dialog is open, the settings sheet included (`back` closes it).

Loop: `ref` (or `tree`) → act on the returned ref → `tree`/`find` again to verify. Refs are valid for one snapshot only; after any UI change take a new one. Prefer `ref <role> <exact accessible name>` over reading refs out of `tree`; it fails on 0 or 2+ matches. `--contains` matches part of a name (`ref link Everything --contains`, since the link is `Everything <count>`); `--in <ref>` searches only inside that element (`ref button Restore --in "$GROUP"`). Compose it inline: `$I ad click "$($I ref button "Save to library")"` (bash) or `$I ad click (bun … ref button "Save to library")` in PowerShell.

Handles that hold in this app (from the live run):

- Sidebar: link `Everything <count>`, links per Space (`Design references <n>`, `Read later <n>`, `Weekend reading <n>`), per-Space menubutton `Actions for <name>` (see features/spaces.md), menubutton `Add a Space` (a `<button>` with `aria-expanded`; Windows maps it `menubutton`, other platforms may say `button`), menubutton `Add` (in the top bar beside `Close sidebar`; under the mascot in the rail), link `Archive`, menubutton `Settings` (the row under Archive — also a `<button>` with `aria-expanded`, so `button` on platforms that don't map it `menubutton`, like the Linux box), menubutton `Close sidebar`. Everything's first grid cell is textbox `Add a note or a link`: Enter saves a note, or a link when the text is one URL; Shift+Enter adds a line.
- The `Add` menubutton opens its menu only through `expand` (a semantic `click` does nothing). Then `tree --surface menu` or `find --role menuitem --name Note --exact`; menu items: Note, Quote, File, Screenshot (a link goes in the add tile).
- Cards are groups named `<Kind>: <title>` (`Note: Untitled note`, `Image: …`, `Article: …`, `Post: …`, `Book: …`, `File: …`); search box is textfield `Search your mind`.
- Routes show as link/document values: `app://local/index.html#/`, `#/add/note`, `#/space/<id>`, `#/archive`.
- A note's body is a textfield named `Note` (contenteditable, `set-value` works). A note card opens the item view like any card, which carries `Edit note`, `Archive`, `Keep in a Space`. `Edit note` reaches `#/item/<id>/write`: `Back`/`Details` buttons, `Discard`/`Save` only while dirty (`Save to library` exists only on the new-note form).
- In-app DOM menus (base-ui popups like the `Item actions` menu behind `Keep in a Space`, and the card context menu) appear via `$I tree --surface menu` with role `menu`/`menuitem`; the native `Menu.popup` bridge exists but no renderer calls it. Confirmations (delete a populated Space, delete forever, discard note edits, install an update) are in-app: an `alertdialog` named by its question in the main window's tree, with `Cancel` focused and a button for the action (`$I ref button 'Delete Space'`). Escape cancels. Radio `Regular` in the Add-a-Space form cannot be clicked; use keyboard (see features/spaces.md).

Retries: a snapshot or find can fail with `atomic replace failed ... os error 1175` and `disposition: {delivery: not_delivered, retry: safe}`. A fresh snapshot/find is the fix — `ref` and `tree` already retry it a few times, so re-run the command when it still fails, and read `db` before repeating any action that may have gone through (just after a save the app is busy enough for `ref` to fail twice). `doctor`'s snapshot check does not retry, so a healthy run can report a transient FAIL there; re-run `doctor` before relaunching. Never repeat an action whose `disposition.retry` is `unsafe` (all successful click/set-value results say so): read state instead. With several `electron.exe` windows only the id from `$I window` is ours.

## Evidence

Per run, in `.artifacts/verify-inkling/<run>/` (gitignored; cleanup and settle never delete it). This is where the run's logs end up too:

```sh
$I shot 01-before          # PNG of our window only -> prints the path
$I db "SELECT kind, title, body, archived FROM items ORDER BY created_at DESC LIMIT 1"   # read-only SQLite
```

A proof shows (1) state before, (2) each user action with the command that did it, (3) the visible result, (4) the stored side effect from `db`, (5) any unexpected `error` envelopes. Write the sequence into `PROOF.md` beside the screenshots. A card without a row, or a row without a card, is not a pass. `db` opens the scratch `library.sqlite3` read-only; it can only be our library. Never write to it, never open the user's real library.

## Cleanup

Run after every run, including failed ones and before you finish:

```sh
bun .claude/skills/verify-inkling/scripts/instance.ts cleanup
```

It stops the recorded pids (graceful `taskkill /T`, then `/F /T` after 4 s; only pids from `run.json` whose command line still names our `.dev`), uninstalls an installer run's test install (refusing if its registry entry survives), verifies nothing referencing `.dev` remains, then deletes the whole `.dev` directory. If something unrecorded still references `.dev` it refuses and lists the pids: close those yourself. It takes about 15 s. Afterwards confirm: `.dev` gone, `ls .artifacts/verify-inkling/<run>/` still lists your evidence, other inkling windows untouched. Idempotent: with no `.dev` it says so and exits 0.

The settle action (`tools/repo/clean-worktree.ts`, see the operational requirement above) does this same `.dev` cleanup, then removes `.dev-library/`, `dist/` and the `node_modules` folders. Both refuse unless run with cwd inside this worktree, and operate only on the exact `<worktree>/.dev` (refused if it is a symlink).

## Helpers

| Script | What |
|---|---|
| `scripts/instance.ts` | `launch [--empty] [--skip-build] [--link <inkling:// link>]`, `launch --installer [--fail]`, `progress`, `doctor`, `window`, `windows`, `ref <role> <name> [--contains] [--in <ref>]`, `tree [snapshot args]`, `ad <agent-desktop args>`, `press <combo>` (Windows SendKeys fallback for punctuation keys), `shot <name>`, `command <name> [field=value ...]`, `state`, `snap <name>`, `db "<SELECT>"`, `capture <url>`, `cleanup` |
| `scripts/web-access-probe.ts` | Probes the live run's loopback web access host without printing its pairing token: auth, Origin, page, asset and WebSocket gates |
| `scripts/clean-dev.ts` | Library, no CLI: stop the run's recorded processes, keep their logs, delete `.dev`; shared guards and process logic for `cleanup` and the settle action |
| `../../../tools/repo/clean-worktree.ts` | The worktree settle action (`Clean up worktree` in `t3.json`): the `.dev` cleanup, then `.dev-library/`, `dist/` and every `node_modules` |

Run with bun (they import `tools/dev/seeded-library.ts` and use `bun:sqlite`). Seed is the source for expected counts; if `seed-data.ts` changes, update the numbers in the feature files.

## Keeping the map current

When a control's accessible name or flow changes, update its file in `features/`. `/maintain-verification-skill` is the loop for keeping the map honest.
