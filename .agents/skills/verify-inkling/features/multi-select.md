# Multi-select and bulk actions

Once selection mode exists, each card shows a selection checkbox keyed `card-select-<id>` and labelled `Select <title>`. Selecting cards shows a selection bar with count, Move to Trash or Restore, and Clear. Bulk Move to Trash or Restore updates every selected card and clears selection. The bar must not overlap cards at narrow widths. In current source a fresh grid does not render an individual checkbox before anything is selected; the visible user-facing way to enter selection mode is the Edit menu's Select All Cards.

## User path

- In the real desktop app, use Edit, Select All Cards to enter selection mode, then click card selection checkboxes. MCP cannot dispatch `edit.select-all` or `edit.clear-selection` today, and a fresh free-form grid exposes no first individual checkbox to click.
- Once selection exists, use `selection-archive-btn` or `selection-clear-btn` in the selection bar.

## Prove it live

Use fixture `demo`.

1. Read two card IDs/names from `qa_get_a11y` in this session. Never reuse IDs from another run.
2. Free-form MCP cannot start selection purely through current user input: `edit.select-all` is outside the `qa_trigger_menu` allowlist, and no first `card-select-<id>` exists before selection mode. Do not claim live proof of that entry point from state injection. For a real-app manual pass, use Edit, Select All Cards, then deselect down to two cards; for MCP evidence, use the Rust state-injected scenario only as layout proof.
3. Once two cards are selected, click `selection-archive-btn`. Inspect archived count increased, visible active count decreased, selection cleared, and the plain toast. Current source does not offer Undo for item trashing.
4. Open Trash, inspect the two cards, select them, click Restore, and inspect active count restored. The same first-selection limitation applies in Trash.
5. Resize to a narrow viewport, repeat selection, snapshot, and audit overlap.

## Automated coverage

- `inkling-qa run`: `pinned_selection_narrow_viewport_and_shuffle_keys` audits the pinned selection bar after directly setting selection state. It does not prove Shift-toggle, Select all, or bulk Trash input.
- `cargo test -p inkling-app --test trash` only covers the Trash header count under a kind filter.
- There is no dedicated current test for user-driven multi-select or bulk Trash, and no current automated proof of the first-selection entry point; say so when changing selection behavior.

## Left out

Drag-selection across empty grid space is not a documented current binding. Prove it from source before documenting it.
