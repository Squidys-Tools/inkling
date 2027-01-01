# Settings

Settings is one modal sheet with eight tabs: General, Appearance, Library, Extension, AI & MCP, Updates, Open Source, and About. Navigation rows are real tabs keyed `settings-tab-<SettingsTab>`; the active pane is `settings-pane-<SettingsTab>` inside `settings-content-scroll`.

General toggles launch at login, keep in tray, auto-import screenshots, and reduced motion. Appearance chooses Dark, Light, Dark High Contrast, or Light High Contrast and Compact/Balanced/Spacious card density. Library shows location, kind counts, size, backup/import controls, and content breakdown; `settings-show-library-btn` appears when persistence exists and `settings-show-log-btn` appears only when the host supplies a log file. Extension shows the loopback browser receiver. AI & MCP controls the local endpoint and read/save permissions. Updates, BOM, and About have their own feature-shaped panels.

When the host supplies AI-app integration state, the AI & MCP tab lists eight known apps: Claude, Claude Code, ChatGPT and Codex, Antigravity, Grok Build, Cursor, VS Code, and LM Studio. Each row then has one Connect or Remove button keyed `setting-ai-<app key>`. Connect asks the backend to install Inkling's MCP configuration for that app. If automatic setup is impossible, the backend can return a manual command shown with `setting-ai-copy-command`. Removing a connected app first replaces its row with a confirmation and `setting-ai-keep` / `setting-ai-remove`; it does not remove on the first click. When the host supplies generic MCP config text, `setting-mcp-copy` copies it and shows a toast.

## User path

- Open Settings with `nav-settings`, Ctrl/Cmd+comma, `app.settings` menu action, or `qa_navigate settings` only as setup.
- Toggles: `setting-launch-login`, `setting-keep-in-tray`, `setting-auto-screenshots`, `setting-reduced-motion`, `setting-automatic-updates`, `setting-mcp-enabled`, `setting-agent-read`, `setting-agent-save`.
- Theme rows: `theme-option-Dark`, `theme-option-Light`, `theme-option-DarkHighContrast`, `theme-option-LightHighContrast`.
- Card density rows: `card-size-Small`, `card-size-Medium`, `card-size-Large`.
- Reader width is not in Settings; it is in the Reader floating bar.

## Prove it live

Use fixture `demo`.

1. Open Settings through the sidebar and inspect all eight tab rows.
2. Click each tab and inspect its pane key and unique content. Snapshot representative tabs rather than asserting every pixel.
3. Toggle each General setting once, then toggle back if the recipe is not about persistence. The fixture is disposable, so persisted final state does not matter within one session.
4. In Appearance, choose Light High Contrast and Spacious. Inspect immediate visible theme/card-size state; return or leave it as the recipe requires.
5. In AI & MCP, toggle endpoint/read/save switches and inspect state. Click `setting-mcp-copy` if the generic config is present and inspect the copy toast. Do not inspect the user's clipboard. The free-form fixture normally has no host MCP-config state, so absence of `setting-mcp-copy` is not itself a product bug.
6. If `setting-ai-apps` is populated in the session, click a connected app's Remove once and inspect the confirmation appears without removal; click `setting-ai-keep` and inspect the row returns. The free-form fixture normally has no host AI-app integration state; use the focused Runtime test for connect/remove request behavior because the interactive fixture does not modify real AI-app configs.
7. In Extension, inspect the loopback address or the explicit no-port message. Connected state can offer `extension-disconnect-btn`.
8. In Open Source, type in `bom-search-input` only after reviewing current focus behavior; the broad scenario proves the field accepts focus/state but not typed filtering. Inspect empty-match and truncation states when present.
9. Audit and snapshot each tab changed.

## Automated coverage

- `cargo test -p inkling-app --test connect_ai`: generic config copy toast, one button for each known AI app, and removal confirmation/keep/remove request flow.
- `inkling-qa run`: `all_settings_tabs_themes_and_bom` covers tab traversal, themes, and BOM state; despite its name, it does not exercise BOM typing/filtering.
- `inkling-qa run`: `real_bom_and_keyboard_quick_preview` covers BOM match and empty states through direct search-state injection.
- `inkling-qa run`: `settings_persistence_roundtrip` toggles General, Appearance, AI & MCP, Updates, and Reader width preferences, reloads SQLite, and verifies persistence.
- `inkling-qa run`: `responsive_viewports_and_themes_matrix` covers Settings across widths/themes.
- Static scenes cover each settings tab, including `settings-ai-mcp`, `settings-extension`, `settings-bom`, and `settings-about`.

## Left out

The free-form harness does not boot the real loopback ConnectRPC/MCP server and must never write real AI-app configuration. AI Connect/Remove proof is the Runtime request flow plus backend integration tests, not mutation of the host machine. Browser pairing belongs to [capture-extension](./capture-extension.md). Actual updater/installer behavior belongs to [updates](./updates.md) and [installer](./installer.md).
