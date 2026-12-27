# inkling (clean architecture staging tree)

Staging workspace for the ground-up Rust + TypeScript rewrite of inkling.
Zero user-visible UI or product behavior changes; once parity and full CI verification
are complete, this tree replaces the repository root atomically.

## Layout

- `crates/` — unified Rust 2024 workspace (typed JSON-RPC 2.0 protocol, SQLite storage, HTML/media/AI/sync engines, HTTP/WS server, daemon, CLI/MCP, companion, installer)
- `packages/` — focused TypeScript packages (`rpc`, `ui`, `editor`, `media`, `library-core`)
- `apps/` — thin app shells (`renderer`, `desktop`, `site`, `extension`, `signal`)
- `packaging/` — native unsigned packaging for Linux (`.deb`, `.AppImage`), macOS (`.dmg`, ad-hoc signed), and Windows (NSIS)
