# Add a note or link from the grid

The first grid cell is a quiet input keyed `add-tile-input` inside `library-add-tile`. It appears in populated Everything, Pile, and Trail grids when the grid is not Trash and no search is typed; an empty grid shows its empty-state actions instead. Enter saves the input. A web address becomes a link card; any other text becomes a note. Shift+Enter inserts a newline instead of saving. Escape leaves the input and keeps the typed words. A successful save clears the tile and refocuses it. The hint changes from `Or drop files anywhere` to `Enter saves · Shift+Enter new line` once text exists. A pasted file, or a pasted picture with no accompanying text, is saved as itself rather than pasted as text.

## User path

- Click `add-tile-input`, type or paste, then press Enter.
- Use Shift+Enter for another line and Escape to leave the tile without saving.

## Prove it live

Use fixture `demo`; the `empty` fixture shows the empty state rather than this tile.

1. Inspect the starting visible and SQLite active counts.
2. Click `add-tile-input`, type `cedar`, press Shift+Enter, type `oil`, and press Enter.
3. Inspect: visible active count rises by one immediately, SQLite active count rises after the persistence sink flushes, and the new note card appears first. The Runtime test proves its body is `cedar\noil`. Snapshot and audit.
4. Click the tile again, type `https://example.org/joinery`, and press Enter. The focused Rust test proves this saves a link with that source URL; free-form state counts prove a row was added.
5. Type words, press Escape, and type one more character. The focused Rust test proves the extra character does not enter the blurred tile, the original words are kept, and nothing is saved.

## Automated coverage

- `cargo test -p inkling-app --test add_tile`: typed text saves as a note, Shift+Enter inserts a newline, a URL saves as a link, and Escape leaves the tile without clearing it.
- `cargo test -p inkling-qa --test paste`: clipboard shortcut behavior for links, duplicate reopening, and modal ownership. It does not inject files or images into the add tile.
- `cargo test -p inkling-app host::tests::a_dropped_file_becomes_a_card_of_its_kind`: direct app-state paste coverage for image, link, and note content plus file/Pile behavior. It does not drive the add tile's `on_input_paste` hook, so pasted file/image handling in the tile itself has no dedicated current end-to-end test; say so when changing it.
- `inkling-qa run`: `capture_validation_and_sqlite_persistence` proves the shared note/link submission path writes SQLite rows.

## Left out

The free-form harness cannot inject clipboard images or files into the input. Global paste and host tests cover shared payload handling, not the tile-specific paste hook. Dropping files onto the grid belongs to [capture files, paste, and drop](./capture-files-paste.md).
