# inkling

inkling is a private visual library: a native **Tauri v2** desktop application for macOS, Linux and Windows powered by a **Rust 2024** backend (`crates/*`), **ConnectRPC** (`dev.getinkling.v1.*` Protobuf contracts), **SeaORM** on SQLite, an official **`rmcp`** MCP endpoint at `/mcp`, and a React, TypeScript, StyleX and Vite renderer (`apps/renderer`). Users save articles, images, screenshots, PDFs, notes, quotes and video links, and find them later by describing them. Search is the only organizer; there are no folders.

## Product rules

Users keep things here they do not want to lose. A change that breaks one of these rules is a bug, however correct its code is.

1. **Capture is instant.** The card appears at once. OCR, extraction, embeddings and indexing run as background jobs on the multi-lane Rust worker (`crates/inkling-jobs`) while the user keeps working.
2. **Performance.** Send summaries and thumbnails over ConnectRPC, not full content. Keep the card grid virtualized (`crates/inkling-layout-wasm`). Load a thumbnail where one will do. Vector search and Smart Space evaluation do not run on every keystroke; a keystroke may run one FTS query, capped at a screenful (`instantSearchLimit`), that starts no embedding. Nothing repaints continuously except the mascot (off-main-thread via `OffscreenCanvas` + `crates/inkling-mascot-wasm`), the sidebar's ring while an upgrade builds the search index, and the card of a newly captured item while its first jobs run, within the caps in `cardFx.ts`. The sidebar's download bar, while a download runs, and a toast's countdown line, while its timer runs, are also allowed to repaint and sit outside them.
3. **Local first.** The library is a SQLite file managed by `crates/inkling-db` (SeaORM + `sea-orm-migration`) plus assets under `assets/items/<id>/`. The network is used only for URLs the user saves (`crates/inkling-fetch`), the cover of a saved book looked up on Open Library by its ISBN, the one-time model download, scheduled GitHub Releases update checks (`crates/inkling-updater`), video embeds the user plays, and web access the user turns on. No account is ever required: the desktop app and a self-hosted library work without one, and send no analytics. Accounts, and the user count they give us, belong only to the hosted service a user chooses to sign up for.
4. **Quiet intelligence.** AI improves search (`crates/inkling-ai`, `crates/inkling-search`) and stays out of the interface: no confidence scores, AI labels or model management. Never rewrite a user's title or note. When AI fails, fall back to metadata and text search. The ink-blot mascot never talks: calm at rest, subtly alive while jobs run, sad only when capture fails.
5. **Visual by type.** Each `ItemKind` in `apps/renderer/src/library/cardModel.ts` has its own card and thumbnail treatment.
6. **Driveable.** Anything a person can do in inkling, a program can do through a named API, not the accessibility tree: a ConnectRPC method in `proto/dev/getinkling/v1/*.proto` (typed bindings in `crates/inkling-proto` and `packages/inkling-rpc`), a command in `packages/inkling-library-core/src/shortcuts.ts`, or a control id in `packages/inkling-ui/src/controls.ts` for the `click` and `select` commands.

Find the real constraint, then build the smallest thing that makes the correct behavior unsurprising. Remove complexity that does not earn its place and add none for show. If a rule here fights the task, say so and get a maintainer's sign-off.

## Workspace layout

- `crates/` — 35 single-responsibility Rust 2024 crates (`inkling-desktop` Tauri v2 host, `inkling-server` Axum ConnectRPC + `/mcp`, `inkling-db` SeaORM, `inkling-jobs`, `inkling-search`, `inkling-ingest`, `inkling-decruft`, `inkling-media`, `inkling-fetch`, `inkling-updater`, `inkling-mcp` via `rmcp`, `inkling-cli`, `inkling-service`, `inkling-signal`, `inkling-mascot-wasm`, `inkling-layout-wasm`, `inkling-goo-wasm`, etc.).
- `proto/` — canonical `dev.getinkling.v1.*` Protobuf contracts with checked-in Rust (`crates/inkling-proto/src/gen/`) and TypeScript (`packages/inkling-rpc/src/gen/`) bindings.
- `packages/` — private TypeScript workspace packages (`inkling-rpc`, `inkling-ui`, `inkling-library-core`, `inkling-editor`, `inkling-media`; never use an `@inkling/*` scope).
- `apps/` — `renderer` (Vite + React + StyleX), `extension` (Chrome MV3 ConnectRPC), and `site` (TanStack Start marketing site + embedded demo).
- `packaging/` — unsigned native Tauri v2 build scripts for Linux, macOS (ad-hoc signed), and Windows.
- `Makefile` — canonical entry point (`make check`, `make test`, `make lint`, `make build`, `make proto`).

## Vocabulary

- **we** and **maintainers** are the people you work for. The **user** is the person using inkling.
- An **item** is one saved thing, as data. A **card** is how an item looks, as UI.
- A **job** is one unit of background work on the persisted, leased queue.
- A **Space** is a collection. A Smart Space is a saved search that runs each time it loads; a regular Space holds items the user picked. On screen and in docs for people, a regular Space is a **Pile** and a Smart Space is a **Trail**; the code, the database and the app's command API keep "Space".
- **Preview** (`bun run --cwd apps/renderer dev`) runs the demo seed in memory with no desktop backend. The **full app** runs `crates/inkling-desktop` (Tauri v2) with the embedded Rust backend.

## Safety

- Someone is working on this computer, and other agents are too. Nothing you run takes the screen, focus, pointer, keyboard or clipboard: no computer use, no OS accessibility, no simulated input.
- Kill only a PID you captured at spawn, or the owner of your port after checking that its command line or cwd is your worktree. Never kill by name or path pattern.
- The developer's real library, the database and assets the installed app owns, is read-only to you. To test with real data, back the database up through SQLite into a scratch directory (a raw copy of a live database is corrupt without its `-wal` and `-shm` files) and copy only the assets your flow needs.
- Never commit a real user item, pairing secret, token, or capture URL with real content.
- Start servers detached, read the port from their output, and poll the log or port instead of sleeping. Stop what you started.

## Work

- Fetched HTML is untrusted: sanitize it on the backend with `ammonia` (`crates/inkling-ingest`, `crates/inkling-decruft`) and on the frontend with `dompurify` (`apps/renderer/src/reader/articleTree.ts`), and pass embeds through the allowlist.
- Keep partial results when extraction fails. A card with a title and domain beats an error card.
- Let TypeScript infer types. Comment only where a reader would likely break something without it.
- The usual defect works on the tested path and is missing elsewhere. Name in your report each that applies: entry points (Add, paste, drag and drop, clipboard, screenshot, deep link); capture kinds (URL, article, image, screenshot, PDF, note, quote, video link, X post, other file); how search reaches a new field; the way back out (trash needs restore, a Space needs rename and a delete that keeps its items); and both preview and the full app.
- Test what breaks quietly: extraction and sanitizing, embed allowlists, OCR scoring, queue leases and recovery, SeaORM migrations, SSRF guards, asset path containment and range requests, external-format parsing, ordering and races.
- Run `make check` (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `bun run typecheck`, `bun run test`, and frontend builds) before pushing.
- A maintainer correction or recurring bug class is a missing constraint: use the `eliminate-correction` skill to turn it into a type, lint or test.
