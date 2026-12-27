# AI tools

Settings > AI tools lets the user's own AI apps and a terminal use this library. **Let AI tools read your library** and **Let AI tools save to your library** are both off at first. `inkling search`, `list`, `get`, `file`, `spaces`, `add` and `mcp` ask the run's library service. Status: **driven** through this skill on Windows: the panel and both switches, terminal `list`/`spaces`/`search`/`get`/`add`/`file`, MCP initialize, tools list and `get_item`, and Codex connect/disconnect in the run's fake home. The commands and MCP server also run from a packaged Linux app in `tools/smoke/agent.ts`. macOS is not driven.

## Sub-features

- `ai-tools-panel` the Settings rail has an **AI tools** section with the two switches, then **Connect** with a switch for each AI app, then **MCP config** with a Copy button. Turning either access switch off applies at once; there is no confirm.
- `ai-tools-off` with a switch off, its commands fail and name the setting; nothing is read or saved.
- `ai-tools-commands` `add` shows the new card in the open window without a reload; `search` and `get` find it. `file` copies the item's stored file without overwriting. The Trash is never listed.
- `ai-tools-mcp` `inkling mcp` lists six tools and answers over standard input and output.

## How to get to it (user POV)

- Choose **Settings**, then **AI tools**. Turn a switch on, then turn on an AI app's switch, or copy the config into any other app.

## Driving it through the app

Preconditions: seeded desktop run, `doctor` all PASS.

- **Open.** `$I command openSettings`, then `$I command click control=settings-ai`. `state.controls` lists `agent-read`, `agent-save`, `copy-mcp-config` and one switch for each AI app: `connect-claude`, `connect-claude-code`, `connect-codex`, `connect-antigravity`, `connect-grok`, `connect-cursor`, `connect-vscode` and `connect-lmstudio`.
- **Stage the terminal.** `bun tools/repo/companion.ts` builds `.artifacts/electron-resources/library-service/inkling-command` (`inkling-command.exe` on Windows). Run it with `--library-directory <the run's library>` before the subcommand.
- **Off first.** With both switches off, `list --limit 1 --json` exits 1 with `Reading is switched off. The user can turn on “Let AI tools read your library” in inkling’s Settings, under AI tools.` `add --note …` exits 1 with the matching `Saving is switched off` sentence.
- **Switches.** `$I command select control=agent-read value=on`, and the same for `agent-save`. `$I snap <name>`.
- **Commands.** `list --limit 2 --json` answers items; `spaces --json` answers the Spaces; `search kyoto --limit 5 --json` finds a seed; `get <id> --json` returns that id. `add --note … --json` answers `status` `created`; read the stored row, then read `state.cards` without reloading and `$I snap <name>`.
- **A file round trip.** Add a small local file with `add <path> --json`; its row has `local_asset_path`. `file <id> --out <copy> --json` writes byte-identical content, and repeating the same output path exits 1 with `is already there` rather than overwriting.
- **MCP.** Pipe an `initialize` request and a `tools/list` request to the same `inkling mcp` process. The tool names are `get_item`, `get_item_image`, `list_items`, `list_spaces`, `save_to_library` and `search_library`. A `tools/call` for `get_item` answers `structuredContent` for the requested id.
- **MCP config.** `click control=copy-mcp-config` puts JSON containing `mcpServers` and `inkling` in `state.desktop.clipboard`; assert those facts without copying the path-bearing config into evidence.
- **Connect safely.** Make a `.codex` folder in `<library>/home` first, then `click control=connect-codex`: the run's fake-home `config.toml` gains an `mcp_servers` inkling entry. Click the switch again, expect confirm label `Remove`, and `$I command answer confirm=true`; the entry is gone. Record that the file changed, not its path-bearing contents.
- **Off last.** Select both access switches `off`; `list` exits 1 and names the setting again.

## Gotchas

- Both switches live in `agent-access.json` beside the database. The service reads it at start and writes it from Settings, so editing it by hand under a running service does nothing.
- A `connect-…` switch edits that AI app's settings. A run gives it `<library>/home` in place of the person's home folder: make the app's own folder there first, such as `.codex`, or the switch finds no app. A program or link it would open goes to `state.desktop.opened`. Under `launch --show` it edits the person's real settings: leave it alone there.
- The config and the copied command hold paths under the user's home folder: keep them out of evidence.
- Saving a link through the agent API writes `metadata.captureSource` `agent`; saving a note, quote or file writes no capture source.
- On Windows the Rust build needs CMake and GNU make on `PATH`. If the leptonica compiler probe fails under a long worktree path, build the same crate with `CARGO_TARGET_DIR` in a short scratch path and copy `inkling-command.exe` and `inkling-library.exe` into `.artifacts/electron-resources/library-service/`; do not edit product code for that local build failure.
