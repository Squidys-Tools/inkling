# inkling

inkling is a private visual library: an Electron app for Windows, macOS and Linux with a React, TypeScript, StyleX and Vite renderer, and Node.js processes on SQLite. Users save articles, images, screenshots, PDFs, notes, quotes and video links, and find them later by describing them. Search is the only organizer; there are no folders.

## Product rules

Users keep things here they do not want to lose. A change that breaks one of these rules is a bug, however correct its code is.

1. **Capture is instant.** The card appears at once. OCR, extraction, embeddings and indexing run as background jobs while the user keeps working.
2. **Performance.** Send summaries and thumbnails over IPC, not full content. Keep the card grid virtualized. Load a thumbnail where one will do. FTS, vector search and Smart Space evaluation do not run on every keystroke. Nothing repaints continuously except the mascot, the sidebar's ring while an upgrade builds the search index, and the card of a newly captured item while its first jobs run, within the caps in `cardFx.ts`. The sidebar's download bar, while a download runs, and a toast's countdown line, while its timer runs, are also allowed to repaint and sit outside them.
3. **Local first.** The library is a SQLite file plus assets under `assets/items/<id>/`. The network is used only for URLs the user saves, the cover of a saved book looked up on Open Library by its ISBN, the one-time model download, update checks, video embeds the user plays, and web access the user turns on. No account is ever required: the desktop app and a self-hosted library work without one, and send no analytics. Accounts, and the user count they give us, belong only to the hosted service a user chooses to sign up for.
4. **Quiet intelligence.** AI improves search and stays out of the interface: no confidence scores, AI labels or model management. Never rewrite a user's title or note. When AI fails, fall back to metadata and text search. The ink-blot mascot never talks: calm at rest, subtly alive while jobs run, sad only when capture fails.
5. **Visual by type.** Each `ItemKind` in `apps/renderer/src/library/cardModel.ts` has its own card and thumbnail treatment.
6. **Driveable.** Anything a person can do in inkling, a program can do through a named API, not the accessibility tree. Library actions are RPCs in `packages/contracts/src/library.ts`; window actions are commands in `packages/contracts/src/shortcuts.ts`, which local programs run with `POST /v1/commands` on the capture receiver. Anything else clickable carries a `data-control` id that the `click` command takes.

Find the real constraint, then build the smallest thing that makes the correct behavior unsurprising. Remove complexity that does not earn its place and add none for show. If a rule here fights the task, say so and get a maintainer's sign-off.

## Vocabulary

- **we** and **maintainers** are the people you work for. The **user** is the person using inkling.
- An **item** is one saved thing, as data. A **card** is how an item looks, as UI.
- **Capture** is getting something in. The Chrome extension in `extension/` uses the **deep link** `inkling://capture?url=...` or the loopback receiver in `apps/desktop/src/capture/server.ts`.
- A **job** is one unit of background work on the persisted, leased queue.
- A **Space** is a collection. A Smart Space is a saved search that runs each time it loads; a regular Space holds items the user picked.

## Safety

- Kill only a PID you captured at spawn, or the owner of your port after checking that its command line or cwd is your worktree. Never kill by name or path pattern (`pkill -f`, `pgrep | kill`): your own agent process has this worktree's path in its argv, and other dev servers run on this machine.
- The developer's real library, the database and assets the installed app owns, is read-only to you. Never start a server against it or open it read-write. To test with real data, back the database up through SQLite into a scratch directory (a raw copy of a live database is corrupt without its `-wal` and `-shm` files) and copy only the assets your flow needs. Data flows into the sandbox, never back.
- Committed files carry no machine-specific cache paths. Never commit a real user item, pairing secret, token, or capture URL with real content.
- Start servers detached, read the port from their output, and poll the log or port instead of sleeping. Stop what you started.

## Code

- The package map, with each process's job, is at the top of `docs/operations/development.md`.
- The Node processes are written with Effect 4, whose API differs a lot from the Effect 3 most models remember. Read `node_modules/effect/AGENTS.md` and `node_modules/effect/ai-docs/` before writing Effect code.
- Fetched HTML is untrusted: sanitize it and pass embeds through the allowlist. Keep the preload bridge narrow. Dev-only and maintainer tooling can stay simple.
- Keep partial results when extraction fails. A card with a title and domain beats an error card.
- Let TypeScript infer types.
- Write a comment only where a reader would likely break something without it: an ordering or race guarantee, a security check, a Chromium, Electron, WebGPU or OS quirk, or an invariant another file relies on. One line where you can, four at most.

## Workflow

- When a GitHub issue tracks the task, read it and its comments first. Open a PR only when asked.
- Before writing tests, calling a change done, or opening a PR, load the `finish-change` skill: it holds the surfaces to check, the testing rules, `verify-inkling` for UI changes, and the PR format.
- A maintainer correction or recurring bug class is a missing constraint: use the `eliminate-correction` skill to turn it into a type, lint or test, and delete the prose it replaces.
