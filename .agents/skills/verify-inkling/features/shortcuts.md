# Keyboard shortcuts

The Keyboard Shortcuts sheet is a grouped reference modal keyed `shortcuts-modal`. It formats keys for the current platform and lists the main Capture, Go to, View, and App bindings. `help.shortcuts` and Ctrl/Cmd+/ open it; `shortcuts-close-btn`, Escape, or Ctrl/Cmd+W close it.

The sheet's listed Shuffle binding is Ctrl/Cmd+Shift+S. The native View menu also gives Shuffle Ctrl/Cmd+2; both are active in the keyboard map. This is an additional binding, not a documentation discrepancy by itself. Despite the `Go to Shuffle` label, both currently draw a fresh whole-library run rather than resuming an existing run.

Active bindings not fully spelled out by the sheet include:

- Ctrl/Cmd+[ and Ctrl/Cmd+] for item stepping, plus bare `[` and `]` in read-only mode;
- Enter and Space on focused cards, including Quick Preview stepping behavior;
- Shuffle letters `k`, `a`, and `s`;
- Ctrl/Cmd+S in Detail, although File, Save Changes exposes the same action;
- Ctrl/Cmd+wheel or pinch card sizing;
- mouse Back/Forward side buttons for opened-item history;
- bare arrows/Home/End behavior whose exact ownership depends on grid, detail, PDF, text focus, or Shuffle.

## User path

- Press Ctrl/Cmd+/ or trigger `help.shortcuts`.
- Modal keys: `shortcuts-modal`, `shortcuts-close-btn`.

## Prove it live

1. Open the sheet with Ctrl/Cmd+/ in fixture `demo`; inspect the groups and platform-formatted key pills.
2. Snapshot and audit the modal in dark and light themes.
3. Close it with Escape, then reopen and close with `shortcuts-close-btn`.
4. Verify representative listed shortcuts through real key input: Ctrl/Cmd+K search, Ctrl/Cmd+1 Everything, Ctrl/Cmd+2 or Ctrl/Cmd+Shift+S Shuffle, Ctrl/Cmd+9 Trash, Ctrl/Cmd+=/-/0 density, Ctrl/Cmd+comma Settings.
5. When changing an unlisted binding, prove it in the feature file that owns it rather than treating the sheet as exhaustive.

## Automated coverage

- Static scene `shortcuts`: modal layout and all listed groups.
- `inkling-qa run`: representative keyboard/menu behavior appears in several scenarios, but there is no dedicated scenario that presses every row in the sheet.
- `cargo test -p inkling-app --test item_keys`, `grid_keys`, `quick_preview`, `shuffle`, `pdf_pages`, and `side_buttons`: focused proof for active navigation bindings the sheet does not fully describe.

## Left out

The sheet is not a complete keymap. Verify `crates/inkling-views-shell/src/keymap.rs` before calling a missing or duplicate shortcut a product bug. Key symbols are platform-formatted; do not expect macOS `Cmd` glyphs on Windows.
