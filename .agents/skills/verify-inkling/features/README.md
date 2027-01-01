# inkling verification map

The maintained index for verifying Inkling's user-facing behavior with `verify-inkling`. Read the feature file for the surface you changed, then drive it. Read [../references/harness.md](../references/harness.md) for exact harness tools, fixture contents, keys, scenes, and limitations.

## Baseline

1. Run `bun .claude/skills/verify-inkling/scripts/qa.ts doctor .artifacts/verify-inkling/doctor` and require exit 0. The runner builds `inkling-qa`; build `inkling-app` before static snapshots.
2. Start recipes from a fresh fixture. The `demo` fixture has 14 active items, 1 archived item, and 4 Spaces, but IDs are regenerated every session. The `empty` fixture has none. The `stress` fixture has 180 notes and 6 Trails.
3. Never use the person's real library, desktop, clipboard, file picker, tray, browser, or an installed Inkling. The QA fixture is temporary and isolated.
4. A proof records visible state and stored state. Use `qa_inspect_state`, `qa_get_a11y`, `qa_audit`, PNGs, and the Rust persistence tests named in each feature file. The harness reference explains the asynchronous timing of SQLite counts before a visible/stored mismatch is treated as a failure.

## Driving conventions

- Prefer the real entry point: click a card or sidebar row, press the shortcut, type in the field, or trigger the native-menu action. Use `qa_navigate` only as setup and say so in the proof.
- Use `qa_click_role` with exact accessible names for cards, and `qa_click_key` for stable keyed controls. Keys and fixture data are listed in [../references/harness.md](../references/harness.md).
- Use `cmd: true` in `qa_press_key` for Ctrl/Cmd shortcuts. `qa_type_text` types into the current focus only.
- Interactive fixture IDs are random. Do not copy an ID from one run into another recipe.
- The interactive demo fixture is kind-poor after its SQLite seed round-trip. Use static scenes for per-kind card rendering.
- The free-form harness cannot resolve native file dialogs, inject clipboard content, restart the same fixture, right-click by key, click with keyboard modifiers, or send Ctrl/Cmd+wheel or pinch input. Coordinate-only right clicks and drags can use logical rectangles from `qa_get_a11y` after correcting for scroll, but they remain weaker evidence; use the focused Rust tests named below for exact gestures.

## Broad live coverage

`target/debug/inkling-qa run --dossier-dir <out>` runs 26 Runtime + SQLite scenarios. They cover onboarding, search and filters, capture validation and persistence, Shuffle, Trash, stress layout, representative native-menu metadata, Spaces, detail editing and reload, every settings tab, themes, BOM search state, fault recovery, responsive viewports, untitled notes, Space rename/delete, bookmark import, quick preview open/close, command palette, smart Trail editing, related items, samples, Markdown edge cases, settings persistence, URL hardening, Unicode/RTL/XSS input, margin-note search, narrow workspace layout, a pinned selection-bar audit, and Shuffle keys. Despite scenario names, the broad suite still does not prove user-driven multiselect entry or actions, Quick Preview action clicks, the full geometric grid-keyboard matrix, Reader rendering, PDF/video/picture stages, narrow Shuffle layout, BOM typing, typed command-palette Enter execution, or every native-menu dispatch. Some of those paths have focused Runtime tests named in their feature files.

`target/debug/inkling-qa snap --app-bin target/debug/inkling-app --out-dir <out>` renders the 12-scene default visual matrix and also runs the scenario suite. Pass `--scenes` for the `site-*` curated states; use static scenes for all nine editorial card kinds, high-contrast themes, modals, onboarding, saved-page and marketing states. On Windows the binaries end in `.exe`.

On this Windows GNU host in the 2026-12-31 pass, direct `inkling-qa run` and the scenario phase of `inkling-qa snap` overflowed the main thread's stack before producing a report.
The default static PNGs rendered first, and `qa_run_suite` through the MCP runner completed all 26 scenarios. Treat the CLI crash as a current harness gap, not as a scenario failure; use MCP suite evidence there until the harness is fixed.

Warning-only audit output is not automatically a pass or a product bug. In the 2026-12-31 pass, all 26 scenarios passed while card grids emitted repeated `LabelInNameMismatch` warnings and `card-select-*` controls emitted `FocusRoleMismatch` warnings. Rune's audit treats every visible descendant of a composite card as label text, while Inkling currently names the card control by its title. The focus warning targets the hover selection checkbox, whose exposed checkbox role is not itself keyboard-focusable; treat that as a product accessibility suspect, not as proven correct behavior. Shuffle, detail, Space, and command-palette surfaces also emitted warning-only `layout::occluded` reports, and static snapshots can carry small overflow warnings. Investigate new or changed warnings; do not use a zero-warning count as the definition of done, and do not silently reuse these known warnings as cover for unrelated accessibility failures.

A feature file names extra focused tests when a path needs the embedded backend, paste/drop injection, file dialogs, permanent delete, backup/restore, CLI/MCP gates, or other behavior outside free-form MCP.

## Features

Last full pass of the native Rust/Rune app: 2026-12-31 on Windows 11 with `x86_64-pc-windows-gnu`. A pass replaces this date; what a feature's drive leaves out is in its own file. macOS and Linux have not been driven in the native harness from this pass.

### Capture and intake

- [Capture a note](./capture-note.md): Quick Capture Note, validation, first-line title derivation, Ctrl/Cmd+N, and blank untitled notes.
- [Add a note or link from the grid](./add-tile.md): first grid cell direct input, typed and pasted text, links, files, and images.
- [Capture a quote](./capture-quote.md): Quick Capture Quote, attribution, source URL, validation, and Ctrl/Cmd+Shift+Q.
- [Capture a link](./capture-link.md): Quick Capture Web Link, host normalization, duplicate reopening, link-kind classification, validation, and Ctrl/Cmd+L.
- [Import links](./link-import.md): Capture Import text and bookmark files, Netscape/Pocket/Raindrop/Instapaper/Readwise parsing, tags, folders, notes, undo.
- [Capture files, paste, and drop](./capture-files-paste.md): Choose files, paste files/images/links/text, drop files, kind detection, size limits, and active-Pile membership.
- [Screenshot capture](./screenshot-capture.md): Quick Capture Screenshot, monitor overlay, region or whole screen, cancel, active-Pile membership.
- [Screenshot auto-import](./screenshot-autoimport.md): watched screenshot folders, dedupe, checkpointing, settling, and failure handling.
- [Capture by deep link](./capture-deep-link.md): `inkling://` save/open/search links, parser hardening, launch and running-app handoff.
- [Capture through the browser extension](./capture-extension.md): pairing approval, capture-only token, page/quote/image/note saves, failure reporting, disconnect.
- [Capture through the inbox](./capture-inbox.md): durable atomic JSON inbox files imported at startup.

### Library workspace

- [Library cards](./library-cards.md): all nine editorial card treatments, date lines, rich post cards, sample images, samples banner, visual matrix.
- [Search](./search.md): workspace search, scope, instant filtering, semantic/color/photo search, kind chips, empty states, imported text.
- [Search command mode](./command-mode.md): leading `>` command palette, Ctrl/Cmd+Shift+P, command execution.
- [Grid keyboard browsing](./grid-keyboard.md): geometric card focus, Enter, Space quick preview, preview stepping and actions.
- [Grid card size](./grid-zoom.md): Ctrl/Cmd+-, Ctrl/Cmd+=, Ctrl/Cmd+0, Ctrl/Cmd+wheel or pinch, settings density, persistence.
- [Multi-select and bulk actions](./multi-select.md): pick circle, modifier and keyboard selection, selection bar, filing/copying, bulk Trash/Restore, Undo, narrow layout.
- [Card actions](./card-actions.md): card context menu, Pile filing, Trail exclusion, copy links/image, drag out, open/copy/show source actions.
- [Trash and restore](./archive-restore.md): Move to Trash, Undo, Trash dates, Restore, Restore all, empty Trash, permanent delete.
- [Shuffle](./shuffle.md): random runs of up to 20 active items, scoped Piles/Trails, filing, Trash/Undo, opening items, closing card.
- [Native menus](./native-menus.md): native menu IDs, keyboard accelerators, settings/about/shortcuts/theme actions.
- [Workspace layout](./workspace-layout.md): sidebar and inspector toggles, resize, responsive widths, high-contrast themes, jobs and error banners.

### Spaces

- [Spaces](./spaces.md): create, validate, rename, recolor, reorder, delete, undo, regular Pile membership, saving searches as Trails, Trail editing/exclusion, and scoped Shuffle.

### Item detail

- [Item detail](./item-detail.md): open, back, previous/next, detail history, mouse side buttons, staged PDF/video/picture/saved-page rendering, source actions, Trash/Restore, delete forever.
- [Edit an item](./edit-note.md): title and body editor, rich notes kept as Markdown, save state, Ctrl/Cmd+S, autosave on navigation and quit, reload persistence.
- [Rename an item](./item-title.md): title editing, untitled fallback, persistence.
- [Reader](./item-reader.md): formatted article reader, images/links/footnotes, width control, edit toggle.
- [Saved pages](./item-saved-page.md): post/link/book/file saved-page presentation, pictures, read-only Markdown, edit toggle.
- [Image viewer](./image-viewer.md): fitted image stage, click/pinch zoom, pan, fallback, and decode lifecycle.
- [Video player](./video-player.md): saved video playback controls, failure state, and edit lifecycle.
- [Item text](./item-reading.md): OCR/PDF/extracted text panel, truncation, selectable text.
- [An item's margin note](./item-note.md): inspector annotation, autosave, save state, search, persistence.
- [Similar items](./item-similar.md): embedding-backed Similar list, local fallback, related jump, empty states.
- [PDF viewer](./pdf-viewer.md): in-app page rendering, thumbnails, zoom, fit width, unreadable fallback.

### Settings and system integration

- [Settings](./settings.md): all eight tabs, General and Appearance preferences, Library panel, Extension panel, AI-app connection, Open Source BOM, About.
- [Backup and restore](./backup-restore.md): export folder, backup contents, additive restore, link-kind repair, labels, failure handling.
- [Bring forward an earlier library](./library-migration.md): 0.1.x library discovery, first-launch migration, original preservation, retry, link-kind repair, and restore compatibility.
- [AI tools](./ai-tools.md): local MCP endpoint, independent read/save gates, `inkling-command` status/search/list/get/file/add/spaces/mcp.
- [CLI triage](./cli-triage.md): private diagnostic folder, redacted counts, log copying, manual fallback, and coding-agent handoff.
- [Updates](./updates.md): status, channel, check/download/install/cancel/retry, sidebar row, missed install warning.
- [Keep running](./keep-running.md): launch at login, keep in tray, close behavior, browser capture availability.
- [Installer](./installer.md): packaging, installer/update handoff, atomic swap and recovery.
- [Keyboard shortcuts](./shortcuts.md): shortcuts modal, listed bindings, and active bindings the sheet does not list.
- [Welcome](./welcome.md): onboarding, demo sample library, empty start, samples removal.

## Removed or absorbed surfaces

- The old hosted Web access/remote-access UI is gone; see [web-access](./web-access.md). Browser capture is covered by the capture-extension feature file; agent access is covered by the AI-tools feature file.
- The Electron/React `.dev` harness, loopback window-state API, web-access probe, TypeScript installer driver, and seeded schema-14 library no longer exist.

## Not covered by the free-form harness

- Real OS file picker, clipboard, drag-in/drag-out byte transport, native screenshot overlay, tray icon, login item, updater feed, packaged installer, and OS-registered deep links. Each feature file names the closest automated coverage and what remains machine-level.
- Semantic/photo model download and ranking quality. The QA session has no job worker; semantic host coverage proves the plumbing with the configured embedder path, not ranking quality.
- Real browser extension execution. Pairing and receiver behavior are covered behind the loopback server; Chrome MV3 behavior belongs to the extension's own tests.
