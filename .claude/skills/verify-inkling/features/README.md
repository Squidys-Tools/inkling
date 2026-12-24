# inkling verification map

The maintained source for verifying inkling's user-facing behavior with the `verify-inkling` skill. Read this index, then drive the matching feature file.

## Baseline preconditions

- Launch with `instance.ts launch` (seeded demo library: Everything shows 99 active items; nine Spaces — six Regular `Design references`/`Read later`/`Weekend reading`/`Japan, spring 2027 🌸`/`Things to read when the internet is down and the kettle is on`/`Gift ideas` and three Smart `Kyoto`/`All my notes`/`Mountains`; the Trash holds 8 cards — 3 trashed copies of active items, ids `archive-5`/`archive-10`/`archive-12`, plus 5 Trash-only seeds). Run `doctor` and require no FAIL.
- Every recipe starts from that state and uses `$I` for `bun .claude/skills/verify-inkling/scripts/instance.ts`.
- Never drive an instance this run did not launch.

## Driving conventions

- Drive through the app's API first (SKILL.md, Drive). Name the route in the proof: `openMenu` dispatches a `contextmenu` event, `navigate` pushes a route and `newSpace` opens the form directly, so they prove the menu, page or form, not a right-click, card click or `+` button; `choose` and `answer` skip the click on the menu item or confirm button.
- `$I command` acts by name, `$I command click control=<id>` and `select` work the named controls, `$I state` reads the route, focus, reachable card ids, open menu, confirm, toasts and named controls, and `$I snap <name>` records the window. Recipes headed "Driving it through the app" use it, with agent-desktop only for the steps they name; the rest still drive real controls through the accessibility tree.
- In Git Bash on Windows, export `MSYS2_ARG_CONV_EXCL='*'` before using `$I`; otherwise Bash rewrites a route value that starts with `/` (as in `to=/item/12`) to a Windows path before Bun sees it, and `navigate` answers 422 `unknown-command`.
- The grid is virtualized: `state.cards` and the tree list the rendered cards, not the library. Count items with `db`.
- Cards are reachable only on a grid with no page over it: if `openMenu item=<id>` does nothing or `ref group '<Kind>: <title>'` finds nothing, close any dialog (`answer`, `back` for the settings sheet, `press key=Escape`), then `$I command navigate to=/`; `navigate` is declined while a dialog is open.
- With agent-desktop, roles differ by platform: a card is `group` `<Kind>: <title>` on Windows (`article` on Linux), a confirm is an `alertdialog` (`alert` on Linux) named by its question with `Cancel` focused, and Escape cancels it. Look up controls by exact accessible name with `$I ref <role> "<name>"`, act with `$I ad click|set-value|expand '<ref>'`, and re-resolve after every UI change. Right after launch the `Add` menu mounts lazily, so `ref menubutton Add` can match 0 while its chunk loads; retry once. On Windows an open confirm wedges `ref`/`tree`: settle it with `$I command answer`.
- After every mutation read the stored row with `$I db "<SELECT>"` and record `$I snap <name>`.

## Proof and skip reporting

- Capture the action and the resulting state: before screenshot, each command, after screenshot, and the row.
- Record the feature ID and entry point with every artifact in `PROOF.md`.
- Report an unreachable path with the command tried and the error code. Do not call it verified through another path.

## Features

Last full pass: 2026-12-24, the desktop app on Linux, the Windows setup window and the packaged service smoke on Windows 11. Last full pass of the desktop app on Windows 11: 2026-12-23. macOS has never been driven. A pass replaces these dates; what a feature's drive leaves out is in its own Status line, which holds no dates, so a pass that finds nothing new touches this line alone. The packaged smoke needs the fixed companion port, which an installed inkling holds (see [keep-running](./keep-running.md)).

- [Capture a note](./capture-note.md): Add > Note > Save to library, Ctrl+Enter.
- [Edit a note](./edit-note.md): note card > write page, or item view > Edit note > Save.
- [Capture a quote](./capture-quote.md): Add > Quote.
- [Capture a link](./capture-link.md): a URL in the add tile (uses the network for the URL you type).
- [Capture by deep link](./capture-deep-link.md): `inkling://capture?url=...` as a launch argument, no GUI.
- [Capture by the extension receiver](./capture-extension.md): POST to the loopback receiver, no GUI.
- [Capture through the inbox](./capture-inbox.md): durable inbox files imported at startup or through the running app's second-instance handoff.
- [Keep running in the tray](./keep-running.md): Settings > Browser extension > After you quit; the background service and its packaged smoke.
- [Screenshot capture](./screenshot-capture.md): Add > Screen, the region/whole-screen overlay with inkling hidden.
- [Search](./search.md): `Search your library`, Ctrl+K, empty state, Clear search, Save as Space, color-word image matches.
- [Search command mode](./command-mode.md): a leading `>` filters commands, Spaces, Archive and Settings sections.
- [Spaces](./spaces.md): create Smart and Regular, rename, file an item (in-app menu), delete (in-app confirm).
- [Shuffle](./shuffle.md): sidebar Shuffle or Ctrl+Shift+S, one item at a time, space-scoped from the row menu.
- [Multi-select and bulk actions](./multi-select.md): card picking, the selection bar, Space filing, copy links, Move to Trash/restore and Undo.
- [Trash and restore](./archive-restore.md): Move to Trash with Undo, the Trash view, Restore, Empty Trash.
- [Similar items](./item-similar.md): item view > Similar, empty state and populated tiles.
- [Rename an item's title](./item-title.md): item view > title > inline field > Enter.
- [An item's own note](./item-note.md): item view > Note field, saved as typed, searchable.
- [Grid card size](./grid-zoom.md): Ctrl+- / Ctrl+= / Ctrl+0 (or Ctrl+wheel) steps the grid's card size; the window's width sets the columns.
- [Grid keyboard browsing and quick preview](./grid-keyboard.md): card focus, spatial arrows, Enter/Space, quick-preview stepping, and item stepping.
- [Item-stage reading page](./item-reading.md): notes, articles and file descriptions read on `/item/<id>`, with truncation and Open the full text.
- [Reader](./item-reader.md): card or item view > Read > Typeface > Esc.
- [PDF viewer](./pdf-viewer.md): item view > Open PDF, page rail and keys, zoom/fit, close.
- [Settings](./settings.md): Settings or Ctrl+, > sheet sections, welcome replay.
- [Import links](./link-import.md): Settings > Storage & backups > Other apps, undo; driven through the web-RPC helper.
- [Updates](./updates.md): Settings > Updates, channel and automatic updates.
- [Web access](./web-access.md): Settings > Web access > Turn on; pairing, browser host, sign-out, off.
- [Auto-import](./screenshot-autoimport.md): Settings > Auto-import watched-folder import.
- [Keyboard shortcuts](./shortcuts.md): `?` > bindings dialog; the commands it lists.
- [Welcome](./welcome.md): first launch on an unfinished library, `launch --empty`; samples and Remove samples.
- [Windows setup window](./installer.md): `launch --installer`, Install, progress pacing, ready, failed.

## Not covered, with the reason

- The OS-level deep link (a browser or the shell opening `inkling://`): only a packaged build registers the scheme, and that build opens the real library. The app's own intake is covered by [capture-deep-link](./capture-deep-link.md).
- File and Screenshot capture pickers and drag and drop: OS input this driver does not reach. Paste is covered: `$I ad clipboard-set '<text>'`, then `$I command press key=v mod=true` with focus outside an editable field saves through the window's paste handler (`captureSource` `clipboard`); proven on Windows on 2026-12-12 and previously on the Linux instabox. See [capture-link](./capture-link.md).
- The screenshot overlay's region drag: an OS pointer drag the harness does not inject; the crop geometry is unit-tested and the overlay's buttons/keys are driven in [screenshot-capture](./screenshot-capture.md).
- Item-view media wheel zoom and pan (`ZoomableMedia`): needs `--headed` wheel input. Its buttons are `media-zoom-smaller` and `media-zoom-larger`.
- The Post item view's `Load post from X` (`XPostFrame`; reloads the embed from x.com over the network): not driven.
- Real update check/download/install and the sidebar update row (`update`, `apps/renderer/src/shell/UpdateRow.tsx`): they need an installed supported build with a configured update feed and a test release; see [updates](./updates.md).
- Keeping inkling running: its real login registration, tray icon and outliving lifecycle: they require a non-portable installed build and machine-level login/tray side effects. The installer harness uses a test companion login value in its generated installer script rather than production registration; the packaged capture path is covered by smoke in [keep-running](./keep-running.md).
- The `inkling triage` CLI and `inkling path add/remove` (the packaged build's terminal commands): triage runs on the app's runtime but opens none of the app's windows — it is a terminal UI that hands a problem to the user's own coding agent, and driving it means a terminal plus a live agent session, both outside this desktop driver. Process-level coverage lives in `tools/smoke/triage.ts` and the triage unit tests.
- Named controls no recipe clicks yet. A new id goes into a recipe, or into this list, and `tools/dev/verify-inkling.test.ts` fails until it does.
  - Window: `minimize-window`, `maximize-window`, `close-window`.
  - Sidebar: `add-space`, `cancel-space`, `dismiss-space-error` (recipes use the `newSpace` command).
  - Item view and reader: `close-item`, `close-reader` (recipes use `back` and Escape); `open-original`, `play-video`, `load-post` (they leave the app or need the network); `show-in-folder` (opens the OS file manager).
  - Note and quote editors: `note-back`, `note-details`, `discard-note`, `save-note`, `quote-back`, `discard-quote`, `save-quote` (recipes use the keys), and `format-bold`, `format-italic`, `format-link`, `format-heading`, `format-quote`, `apply-link`, `remove-link`.
  - Settings: `export-copy`, `restore-copy` (native pickers); `cancel-disconnect`, `confirm-disconnect`; `copy-remote-link`, `open-remote-link`, `signaling-server`, `default-signaling-server`; `forget-library` (the hosted app only).
- A toast's `Undo` and `Dismiss notification` are the controls `toast-<id>` and `dismiss-<id>`.
