# AI tools

Inkling exposes local AI access in two related ways: a local MCP endpoint for running clients and the `inkling-command` binary for command-line or stdio MCP use. Access is intentionally gated. AI agent read and AI agent save are independent settings; read covers search/list/spaces/get/file behavior, while save covers adding notes, quotes, links, and files. The MCP endpoint enable preference is persisted, but in current source the embedded `/mcp` router is mounted whenever the backend runs. There is no dedicated test that the endpoint toggle rejects MCP traffic, and free-form QA does not boot the real loopback endpoint, so endpoint enforcement is unverified.

`inkling-command` currently opens the selected library database directly rather than requiring a running app. Its parser accepts `--server-url` and `--port`, but the current command path discards that endpoint; do not describe those flags as a working remote-client mode. It supports `status`, `search`, `list`, `get`, `file`, `add`, `spaces`, `triage`, and `mcp`. `search` and `list` accept `--kind`, `--space`, `--since`, and `--until`; `list` also accepts `--cursor` from the previous page's `next`. Search uses the already downloaded local embedding model when available. JSON output is sanitized against terminal control and bidirectional override characters.

`inkling-command triage` creates a disposable folder outside the library containing a playbook, copied logs, environment facts, and a counts-only library check; see [CLI triage](./cli-triage.md). It does not write to the library and does not send anything itself. It then offers to hand the folder to the user's own installed Claude Code, Codex, or Antigravity agent after explaining what that agent will read. Logs can name files or links even though the check itself is counts-only; the command tells the user this before handing over.

## User path

- Settings, AI & MCP: `setting-mcp-enabled`, `setting-agent-read`, `setting-agent-save`, `setting-mcp-copy`, known app rows `setting-ai-<app key>`, and removal confirmation `setting-ai-keep`/`setting-ai-remove`.
- CLI examples use the repository binary name `inkling-command`; its command-line help displays the command name `inkling`.
- Run CLI tests only against disposable `--library` directories.

## Prove it live

Do not connect real AI applications or mutate their configuration during a verification pass.

1. In fixture `demo`, open Settings, AI & MCP and inspect endpoint/read/save toggles plus app rows when the host reports them.
2. Toggle read/save and inspect visible state. Persistence is covered by the scenario below.
3. Click `setting-mcp-copy` when config text is present and inspect only the toast, not the user's clipboard.
4. For removal UX, use the Runtime test or inject no real host state: one click asks, `setting-ai-keep` cancels, `setting-ai-remove` sends the removal request.
5. Run CLI commands against a temporary library only after enabling the access settings in that temporary database, or run the integration test binary. Never point the CLI at the user's real library for a proof.
6. When changing triage, inspect the generated disposable folder, playbook, log copy rules, and agent handoff text. Do not actually launch an agent that uploads logs unless the user explicitly asks.

## Automated coverage

- `cargo test -p inkling-app --test connect_ai`: settings copy toast, known app rows, and removal confirmation.
- `cargo test -p inkling-cli --test command`: read/save gates, add/list/get/file behavior, narrowing by kind/space/date, pagination cursor, missing kind/space errors, archived-item exclusion, output shape, and refusal messages.
- `cargo test -p inkling-cli triage`: triage helper validation and path/agent discovery unit coverage. A full interactive agent handoff is not automated.
- `cargo test -p inkling-app --lib host::ai_apps` covers connector config rewrite, preservation, failure, and fallback-command behavior; `cargo test -p inkling-app --lib host::agent` covers the launch command written into that config.
- `cargo test -p inkling-mcp`: official rmcp tool surface and permission gates.
- `cargo test -p inkling-server`: agent service gates and local endpoint behavior.
- `inkling-qa run`: `settings_persistence_roundtrip` proves AI & MCP preference persistence, not live endpoint availability.

## Left out

The QA harness does not boot the real loopback ConnectRPC or MCP HTTP endpoint. Positive `search` output quality, positive `spaces` output, and positive link capture still have limited or no dedicated CLI assertions; add focused tests when changing them. One-click app installation is host integration and must be tested in a disposable host/home-directory harness, never the user's real AI apps.
