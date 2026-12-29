# AI tools

Inkling exposes a local MCP endpoint and a separate `inkling-command` CLI. Read access and save access are independent user settings. When read is off, search/list/get/file/spaces refuse. When save is off, add refuses. When enabled, agents can search, list, read items and Spaces, copy out files, and save notes, quotes, links, or local files. Trash rows are not normal read results. In current source the `mcp.enabled` preference is persisted, but the embedded `/mcp` router is mounted whenever the backend runs; there is no dedicated test that the endpoint toggle rejects MCP traffic. Treat endpoint-enable behavior as unverified unless that changes.

## User path

- Settings, AI & MCP: `setting-mcp-enabled`, `setting-agent-read`, `setting-agent-save`.
- CLI: `inkling-command --library <path> status|search|list|get|file|add|spaces|mcp`.

## Prove it live

Free-form MCP can prove the Settings controls, not a real MCP client. Use temporary libraries for CLI tests.

1. Open Settings, AI & MCP and inspect the endpoint and three toggles. Snapshot and audit.
2. Toggle read/save and inspect state. Do not connect the user's real AI client.
3. Run `cargo test -p inkling-cli --test command` for boundary behavior. The CLI opens the SQLite library directly; it does not prove the running app's HTTP endpoint.
4. Run `cargo test -p inkling-mcp` and relevant `inkling-server` tests when changing MCP tools or HTTP behavior.

## Automated coverage

- `cargo test -p inkling-cli --test command`: read/save refusals, note/quote/file adds, positive list/get behavior, file copy-out, existing-file protection, Trash exclusion, and argument errors. Positive search output and `spaces` output have no dedicated current CLI test; say so when changing them.
- `cargo test -p inkling-mcp`: rmcp tool schema and server behavior.
- `cargo test -p inkling-server`: agent service gates and local endpoint behavior.

## Left out

Real MCP client compatibility, long-running stdio client lifecycles, and network namespace/firewall behavior need client-specific integration tests. Never point tests at the user's real library.
