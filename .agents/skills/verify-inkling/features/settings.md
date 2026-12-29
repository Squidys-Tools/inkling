# Settings

Settings is a full sheet with eight tabs: General, Appearance, Library, Extension, AI & MCP, Updates, Open Source, and About. General controls login/tray/screenshot/motion preferences. Appearance controls theme and card density. Library shows location, counts, size, backup/restore, import, content breakdown, and a Show Log button when the host has a log file. Extension and AI & MCP control local integrations. Open Source searches the real workspace BOM. About shows version and product identity.

## User path

- Press Ctrl/Cmd+, trigger `app.settings`, or click `nav-settings`.
- Tabs are `settings-tab-General` through `settings-tab-About`; close with `settings-close-btn` or Escape.

## Prove it live

Use fixture `demo`.

1. Open Settings and inspect `settings-modal`. Audit and snapshot.
2. Click all eight tab keys in order. Inspect `settings-pane-<Tab>` changes and no tab clips or overlaps.
3. General: toggle one setting, close/reopen, inspect state. Do not expect the OS login item or tray to change in the in-process fixture.
4. Appearance: choose each `theme-option-<Mode>` and `card-size-<Size>`; inspect `qa_inspect_state` and take one PNG per changed visual state.
5. Library: inspect path/counts/database label, `settings-export-backup-btn`, `settings-restore-backup-btn`, import controls, and content breakdown. `settings-show-library-btn` appears when persistence exists; `settings-show-log-btn` appears only when the host supplies a log file, so it is normally absent in the free-form fixture.
6. Extension and AI & MCP: inspect endpoint copy and toggles.
7. Open Source: type a query in `bom-search-input`, inspect filtered rows and empty state, then clear.
8. About: inspect version and snapshot.

## Automated coverage

- `inkling-qa run`: `all_settings_tabs_themes_and_bom` audits every tab and switches one high-contrast theme. Despite its name, it does not exercise BOM filtering.
- `inkling-qa run`: `real_bom_and_keyboard_quick_preview` covers BOM match and empty states through direct search-state injection.
- `inkling-qa run`: `settings_persistence_roundtrip` covers persisted preferences.
- Static scene `settings-appearance` and `settings-bom` cover visual presentation.

## Left out

OS-side effects of login/tray settings, real file pickers, real updater feed, real browser connection, real MCP clients, and real reveal-in-file-manager behavior are covered in their own feature files or remain machine-level.
