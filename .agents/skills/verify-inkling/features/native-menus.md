# Native menus

Inkling uses native OS menus in the real desktop shell. Menu actions include app about/settings/updates, capture commands, save, find, command palette, selection actions, navigation, layout zoom, sidebar/inspector/theme toggles, screenshot, backup, and help. Accelerators use the platform's command modifier. Menu state must stay in sync with app state.

## User path

- Use the operating system's application menu bar or its keyboard accelerators.
- In QA, `qa_trigger_menu` directly dispatches a small allowlist of equivalent state actions. It is not a literal OS-menu click, so name it in evidence.

`qa_trigger_menu` currently accepts: `app.about`, `app.updates`, `app.settings`, `file.new-note`, `file.new-quote`, `file.capture-url`, `file.import`, `edit.find`, `view.everything`, `view.shuffle`, `view.trash`, `view.sidebar`, `view.inspector`, `view.theme-dark`, `view.theme-light`, `help.shortcuts`, and `help.licenses`.

## Prove it live

Use fixture `demo`.

1. Trigger `app.settings`; inspect Settings open. Close it.
2. Trigger `view.sidebar` twice; inspect `sidebar_open` toggles false then true.
3. Trigger `view.inspector` with a card selected/open; inspect Inspector state.
4. Trigger `view.theme-light`, snapshot, then restore dark with `view.theme-dark`.
5. Trigger `help.shortcuts` and `app.about` in separate runs or after closing each modal; inspect the right modal.
6. When changing capture accelerators, trigger `file.new-note` and compare with the Ctrl/Cmd+N path.
7. For menu actions outside the MCP allowlist, use the equivalent real keyboard shortcut or visible control and state clearly that the native menu item itself was not driven.

## Automated coverage

- `inkling-qa run`: `stress_180_cards_and_native_menus` checks representative IDs/groups in the 17-entry `MENU_DESCRIPTORS` audit subset plus platform shortcut formatting. It neither checks every entry nor dispatches menu actions.
- `inkling-qa run`: `all_settings_tabs_themes_and_bom` covers settings/theme surfaces that menu actions open.
- `crates/inkling-views-shell` has a menu-construction smoke test only; it does not dispatch the actions.

## Left out

The actual OS menu bar, native accelerator registration, menu enablement while fullscreen, and platform menu styling are host integration. `qa_trigger_menu` proves the action, not OS presentation. The MCP allowlist and `MENU_DESCRIPTORS` currently differ; treat uncovered items as unverified rather than assuming either list is complete.
