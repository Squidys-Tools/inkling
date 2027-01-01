# Native menus

Inkling builds a real native menu structure for the application, File, Edit, View, Help, and macOS Dock actions. Menu items call the same state transitions as in-window controls. Windows/Linux in-window menu presentation and macOS native dispatch are host integration; the QA trigger only performs hardcoded state transitions and is not proof that the operating system delivered a menu event.

File includes New Untitled Note (Ctrl/Cmd+Shift+N), New Note (Ctrl/Cmd+N), Save Changes (Ctrl/Cmd+S), New Quote (Ctrl/Cmd+Shift+Q), Save Web Link (Ctrl/Cmd+L), Take Screenshot, New Pile, Import Bookmarks, and Library Backup & Export. Edit includes Find, Command Palette, Select All Cards, Clear Selection, and Restore All from Trash. View includes Everything (Ctrl/Cmd+1), Shuffle (Ctrl/Cmd+2), Trash (Ctrl/Cmd+9), sidebar and inspector toggles, card-size actions, Dark/Light themes, and Toggle High Contrast. Help includes Keyboard Shortcuts (Ctrl/Cmd+/) and Open Source Licenses. macOS Dock actions are New Note, Save Web Link, and Open Shuffle.

`MENU_DESCRIPTORS` is a canonical 17-entry audit subset, not the full menu. It includes `file.screenshot` and `edit.command-palette`, which MCP cannot trigger, and omits `view.theme-dark` and `view.theme-light`, which MCP can trigger. Separately, `qa_trigger_menu` accepts its own 17-ID allowlist. Treat mismatches as harness coverage boundaries, not as proof of native menu behavior.

## User path

Use real menu interaction only on a machine/session dedicated to that proof. In free-form MCP, `qa_trigger_menu` is the closest available driver.

Triggerable MCP IDs:

```text
app.about app.updates app.settings
file.new-note file.new-quote file.capture-url file.import
edit.find
view.everything view.shuffle view.trash view.sidebar view.inspector
view.theme-dark view.theme-light
help.shortcuts help.licenses
```

Built but not triggerable through MCP today include `file.new-untitled`, `file.save`, `file.screenshot`, `file.new-space`, `file.export`, `edit.command-palette`, `edit.select-all`, `edit.clear-selection`, `edit.restore-all-trash`, `view.zoom-in`, `view.zoom-out`, `view.zoom-reset`, `view.high-contrast`, and Dock IDs.

In free-form MCP, `qa_trigger_menu edit.find` does not focus the search field: typing immediately afterward does not change the search query. Ctrl/Cmd+K does focus it through the keymap. Treat the menu Find action as a product suspect, not as proven. Source shows the same missing text-focus handoff in the native Command Palette menu callback, while Ctrl/Cmd+Shift+P in the keymap does focus the input. MCP cannot dispatch `edit.command-palette`, so leave that native-menu path unverified rather than calling it proven.

## Prove it live

1. In fixture `demo`, trigger `app.settings` and inspect Settings opens.
2. Trigger `file.new-note` and inspect Capture opens on Note; close it.
3. Trigger `edit.find` and record the current focus behavior explicitly; do not treat it as correct merely because the action returns success. Compare it with Ctrl/Cmd+K when diagnosing the suspect handoff.
4. Trigger `view.everything`, `view.shuffle`, `view.trash`, `view.sidebar`, and `view.inspector`; inspect route or pane state each time.
5. Trigger `view.theme-dark` and `view.theme-light` and inspect `qa_inspect_state` theme plus visual PNG.
6. Trigger `help.shortcuts` and `help.licenses`; inspect the modal or settings pane.
7. Do not claim these are OS-native dispatches. Say they are the QA trigger paths.

For real native-menu proof, use a manual host run in a disposable environment and record platform, menu path, accelerator, and result. Keep that separate from MCP evidence.

## Automated coverage

- `inkling-qa run`: `stress_180_cards_and_native_menus` checks representative IDs/groups in the 17-entry `MENU_DESCRIPTORS` audit subset plus platform shortcut formatting. It neither checks every entry nor dispatches menu actions.
- `cargo test -p inkling-views-shell` includes menu construction smoke coverage.
- Keyboard-map tests and feature-specific Runtime tests cover the equivalent shortcuts/actions where they exist.
- Static scene `shortcuts` covers the shortcuts sheet, not native menu rendering.

## Left out

Native OS menu delivery, macOS Dock menus, Windows/Linux menu-bar integration, accelerators delivered by the operating system, and platform-specific Hide/Quit items are outside free-form MCP. Verify them manually per platform when menu construction or host wiring changes.
