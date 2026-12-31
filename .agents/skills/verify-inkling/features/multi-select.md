# Multi-select and bulk actions

Cards can be picked without opening them. Hovering or keyboard-focusing a card reveals its selection circle `card-select-<id>`; clicking it toggles that card. The circle remains visible while anything is selected. Ctrl/Cmd+click toggles one card, Shift+click selects through the visible range to it, and Shift+arrow selects through keyboard focus movement. Ctrl/Cmd+A selects all visible cards. Edit, Select All Cards is the native-menu equivalent.

Once selection exists, the bottom selection bar shows the count and offers Add to Pile, Copy links when selected cards have web links, Move to Trash or Restore, and Clear. Inside a regular Pile it also offers Remove from Pile. Pile menu rows are `selection-pile-<space id>`. Filing and trashing show Undo where they changed something. Archiving removes the acted cards from selection; copying links leaves selection intact, and filing only drops picks that are no longer visible. The bar must not overlap cards at narrow widths.

## User path

- Enter selection with the hover/focus circle, Ctrl/Cmd+click, Shift+click, Shift+arrow, Ctrl/Cmd+A, or Edit, Select All Cards.
- Once selection exists, use `selection-pile-btn`, `selection-unpile-btn`, `selection-copy-btn`, `selection-archive-btn`, or `selection-clear-btn`.
- Backspace or Delete moves picked active cards to Trash. Escape clears selection before it clears search or leaves the grid.

## Prove it live

Use fixture `demo`.

1. Press Right to focus the first card, then Shift+ArrowDown. Inspect `selection-bar` and a nonzero selection count in `qa_inspect_state`. The exact count can include cards between the endpoints in visible order; use the Runtime test for endpoint semantics. This is real keyboard entry and does not need state injection.
2. Note the selected count, click `selection-archive-btn` (or press Backspace while text input does not own the key), and inspect archived count increased by that count, visible active count decreased, selection cleared, and a matching `Moved <n> items to Trash.` toast with Undo. SQLite counts can lag while the persistence sink flushes; inspect them again after a later step before using them as stored proof.
3. Click `toast-action-btn`; inspect the same number of items active again.
4. Press Ctrl/Cmd+A; inspect every visible card selected. Press Escape; inspect selection cleared.
5. In a fixture with a regular Pile, select two cards, use `selection-pile-btn` and one `selection-pile-<id>` row, inspect membership in the Pile, then use the filing toast's Undo and inspect only that filing reversed.
6. Open Trash, select two archived cards by keyboard, click Restore, and inspect active count restored.
7. Resize to a narrow viewport, repeat selection, snapshot, and audit overlap.

Modifier-click and hover-circle input are not fully expressible in free-form MCP: plain `qa_click` carries no keyboard modifiers, and `qa_hover` takes coordinates only. Use keyboard entry for live proof and the Runtime tests below for those pointer paths.

## Automated coverage

- `cargo test -p inkling-app --test pick_circle`: hover reveals the circle and clicking it toggles selection without opening the card.
- `cargo test -p inkling-app --test item_keys`: Ctrl/Cmd-click toggles one card, Shift-click selects through the range, Ctrl/Cmd+A selects visible cards, Backspace trashes them, and Undo restores them.
- `cargo test -p inkling-app --test grid_keys`: Shift+arrow range selection and clearing selection when search/filter changes.
- `cargo test -p inkling-app --test pick_bar`: selected cards are filed into a Pile and Undo removes only that filing.
- `inkling-qa run`: `pinned_selection_narrow_viewport_and_shuffle_keys` audits the pinned selection bar after directly setting selection state. It does not prove user entry or bulk Trash input.
- `cargo test -p inkling-app --test trash` only covers the Trash header count under a kind filter.

## Left out

Drag-selection across empty grid space is not a documented current binding. Prove it from source before documenting it. Clipboard contents for Copy links are host integration; Runtime tests capture the copy request rather than reading the user's clipboard.
