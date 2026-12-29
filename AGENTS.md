# inkling

inkling is a private visual library: a native **Rust 2024** desktop application for macOS, Linux, and Windows built with **Anomaly Rune** (`crates/inkling-app`, `crates/inkling-app-state`, `crates/inkling-rune-kit`, `crates/inkling-views-library`, `crates/inkling-views-shell`) and an embedded Rust backend (`crates/inkling-server` ConnectRPC, **SeaORM** on SQLite, multi-lane `crates/inkling-jobs`, and an official **`rmcp`** MCP endpoint at `/mcp`). Users save articles, images, screenshots, PDFs, notes, quotes, books, and video links, and find them later by describing them.

> **Important:** The legacy React/TypeScript/Tauri desktop renderer (`apps/renderer`, `packages/inkling-editor`, `packages/inkling-media`, `packages/inkling-bom`) has been removed. All desktop UI, state, native OS menus, and automated QA (`crates/inkling-qa`) live exclusively in Rust.

## Product rules

Users keep things here they do not want to lose. A change that breaks one of these rules is a bug, however correct its code is.

1. **Capture is instant.** The card appears at once. OCR, extraction, embeddings and indexing run as background jobs on the multi-lane Rust worker (`crates/inkling-jobs`) while the user keeps working.
2. **Performance.** Keep all SQLite, disk, and network I/O off the Rune render thread. Vector search and Smart Space evaluation do not run on every keystroke; a keystroke runs fast local filtering or FTS5.
3. **Local first.** The library is a SQLite file managed by `crates/inkling-db` (SeaORM + `sea-orm-migration`) plus assets under `assets/items/<id>/`. No account is ever required and the desktop app sends no analytics.
4. **Quiet intelligence.** AI improves search (`crates/inkling-ai`, `crates/inkling-search`) and stays out of the interface: no confidence scores or AI labels. Never rewrite a user's title or note. The ink-blot mascot (`crates/inkling-mascot-wasm`) never talks: calm at rest, subtly alive while jobs run, sad only when capture fails.
5. **Visual by type.** Each `ItemKind` has its own editorial card treatment in `crates/inkling-views-library/src/cards/`.
6. **Driveable & testable.** Every desktop view and interactive workflow is exercised headlessly in pure Rust via `crates/inkling-qa` (live `CpuPainter` PNG renders, WAI-ARIA audits, keyboard/pointer simulation, SQLite persistence reload round-trips, and an `rmcp` MCP QA server).

## Workspace layout

- `crates/` — single-responsibility Rust 2024 crates:
  - **Native Desktop UI & QA**: `inkling-app`, `inkling-app-state`, `inkling-rune-kit`, `inkling-views-library`, `inkling-views-shell`, `inkling-qa`
  - **Embedded Backend & Core**: `inkling-desktop`, `inkling-server`, `inkling-db`, `inkling-jobs`, `inkling-search`, `inkling-ai`, `inkling-ingest`, `inkling-decruft`, `inkling-media`, `inkling-fetch`, `inkling-ocr`, `inkling-pdf`, `inkling-epub`, `inkling-bookmarks`, `inkling-sync`, `inkling-updater`, `inkling-bom`, `inkling-mcp`, `inkling-cli`, `inkling-service`, `inkling-proto`, `inkling-protocol`, `inkling-core`
  - **Shared Graphics & Layout Engines**: `inkling-mascot-wasm`, `inkling-layout-wasm`, `inkling-goo-wasm`, `inkling-pixels-wasm`, `inkling-search-wasm`, `inkling-wasm-abi`
- `proto/` — canonical `dev.getinkling.v1.*` Protobuf contracts.
- `apps/extension` — Chrome MV3 capture extension.
- `apps/site` — marketing site (being migrated to pure Rust + WASM).
- `packaging/` — native build scripts for Linux, macOS, and Windows.
- `Makefile` — canonical entry point (`make check`, `make test`, `make lint`, `make build`).

## Vocabulary

- On screen and in docs for people, a regular Space is a **Pile** (items the user picked) and a Smart Space is a **Trail** (a saved search). The code, the database and the RPC API keep "Space". `tools/repo/vocabulary.test.ts` checks the interface.

## Work

- Fetched HTML is untrusted: sanitize it on the backend with `ammonia` (`crates/inkling-ingest`, `crates/inkling-decruft`) and pass embeds through the allowlist.
- Keep partial results when extraction fails. A card with a title and domain beats an error card.
- Keep modules focused and `mod.rs` files thin re-exporters.
- Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo run -p inkling-qa -- run` before pushing.
