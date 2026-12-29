# Rename an item

An item's title is edited in `detail-title-input` on the detail stage. Empty titles fall back to the generic visible label `Untitled item` in current source. The app does not generate or rewrite the title's words; saving trims leading and trailing whitespace in current source. Saving updates the card and stored item.

## User path

- Open an item, edit `detail-title-input`, click `detail-save-btn` or press Ctrl/Cmd+S.

## Prove it live

Use fixture `demo` or a note created in `empty`.

1. Open an item and inspect its current card accessible name.
2. Edit `detail-title-input` to a unique title and save.
3. Return to the grid and inspect the card's accessible name/title.
4. Reopen detail and inspect the title persisted in the visible state.
5. Clear the title, save, and inspect the untitled fallback if changing fallback behavior.
6. Snapshot and audit detail and grid states.

## Automated coverage

- `cargo test -p inkling-app --test item_edits`: title/body editing and write-through.
- `cargo test -p inkling-app --test saved_cards`: saved card titles and descriptions after SQLite reload.
- `inkling-qa run`: `detail_reader_editor_and_persistence` covers editor persistence.

## Left out

Reload proof is automated for the same reason as other SQLite round-trips. There is no separate inline grid rename field in the native app.
