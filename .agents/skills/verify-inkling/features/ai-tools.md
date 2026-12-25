# AI tools

Settings > AI tools lets the user's own AI apps and a terminal use this library. **Let AI tools read your library** and **Let AI tools save to your library** are both off at first. `inkling search`, `list`, `get`, `file`, `spaces`, `add` and `mcp` ask the run's library service. Status: **not yet driven** through this skill; the commands and the MCP server run from a packaged Linux app in `tools/smoke/agent.ts`, and the panel and its read switch were driven once with Playwright on Linux.

## Sub-features

- `ai-tools-panel` the Settings rail has an **AI tools** section with the two switches, then **Connect** with a switch for each AI app, then **MCP config** with a Copy button. Turning a switch off asks in a dialog that the `answer` command settles.
- `ai-tools-off` with a switch off, its commands fail and name the setting; nothing is read or saved.
- `ai-tools-commands` `add` shows the new card in the open window without a reload; `search` and `get` find it; the Trash is never listed.
- `ai-tools-mcp` `inkling mcp` lists six tools and answers over standard input and output.

## How to get to it (user POV)

- Choose **Settings**, then **AI tools**. Turn a switch on, then turn on an AI app's switch, or copy the config into any other app.

## Driving it through the app

Preconditions: seeded desktop run, `doctor` all PASS.

- **Open.** `$I command openSettings`, then `$I command click control=settings-ai`. `state.controls` lists `agent-read`, `agent-save`, `copy-mcp-config` and one switch for each AI app: `connect-claude`, `connect-claude-code`, `connect-codex`, `connect-antigravity`, `connect-grok`, `connect-cursor`, `connect-vscode` and `connect-lmstudio`.
- **Switches.** `$I command select control=agent-read value=on`, and the same for `agent-save`. `$I snap <name>`.
- **Commands.** Stage the Rust programs with `bun tools/repo/companion.ts`, then run `.artifacts/electron-resources/library-service/inkling-command` with `--library-directory <the run's library>`: `add --note …`, then `search …`. The card appears in the window.
- **Off.** Select both switches `off`; `list` exits 1 and names the setting.

## Gotchas

- Both switches live in `agent-access.json` beside the database. The service reads it at start and writes it from Settings, so editing it by hand under a running service does nothing.
- A `connect-…` switch edits that AI app's settings. A run gives it `<library>/home` in place of the person's home folder: make the app's own folder there first, such as `.codex`, or the switch finds no app. A program or link it would open goes to `state.desktop.opened`. Under `launch --show` it edits the person's real settings: leave it alone there.
- The config and the copied command hold paths under the user's home folder: keep them out of evidence.
