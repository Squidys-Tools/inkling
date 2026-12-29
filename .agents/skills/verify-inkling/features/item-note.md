# An item's margin note

The Inspector can hold the user's own margin note for an open non-note item. It is separate from imported notes and extracted text. Editing marks detail dirty, Save persists it with the item, and its text is searchable.

## User path

- Open a non-note item, open Inspector, type in `inspector-margin-note`, then click `inspector-save-note-btn` or detail Save.

## Prove it live

Use fixture `demo`.

1. Open an article/image/file-like item and Inspector.
2. Inspect `inspector-margin-note-section`; it is not expected for a note item itself.
3. Type unique text such as `unique-xylophone-margin-annotation` and save.
4. Inspect dirty state through the detail Save button becoming prominent before saving, then the `Saved changes.` toast after saving. There are no persistent `Unsaved`/`Saved` labels in current source. SQLite row counts do not change for an edit; use the reload scenario for content persistence.
5. Return to the grid, search the unique text, and inspect the item is found.
6. Snapshot and audit the Inspector.

## Automated coverage

- `inkling-qa run`: `bookmarks_html_import_and_margin_note` covers margin-note persistence after reload.
- `inkling-qa run`: `margin_note_search_and_file_filter` covers search behavior and file filtering.
- `cargo test -p inkling-app --test item_edits` covers detail note write-through where applicable.

## Left out

Imported notes are provenance metadata in `inspector-imported`, not the user's editable margin note. Keep the two distinct in proofs.
