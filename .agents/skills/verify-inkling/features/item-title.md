# Rename an item

`detail-title-input` edits an item title in Detail Edit mode. Clearing the title is a real persisted state, not a failed edit: empty titles usually fall back to the generic visible label `Untitled item`, while a link with no title can instead be known by its source label when it has both a source URL and that label. Saving trims leading and trailing whitespace in current source and writes only the title field when that is the only field changed.

For notes saved through Quick Capture without a title, Inkling derives a title from the first non-empty body line, strips leading Markdown heading marks, and caps it at 80 characters. Renaming or clearing a note after capture is a user edit; editing a note body does not continually rewrite a user title.

## User path

- Open an item, enter Edit mode if needed, click `detail-title-input`, edit the title, then click `detail-save-btn` or press Ctrl/Cmd+S.
- Back autosaves a dirty title just like other detail edits.

## Prove it live

1. Open a disposable demo item and click `detail-reader-toggle` if it starts in Read mode.
2. Replace the title with `QA renamed title`. Inspect `Unsaved` and save with Ctrl/Cmd+S.
3. Return to the grid and inspect the card title changed.
4. Reopen the item, clear the title, save, return, and inspect the card uses its untitled fallback rather than keeping the old title.
5. For note-title derivation, capture a note whose first body line is a Markdown heading and inspect the saved card title.

## Automated coverage

- `cargo test -p inkling-app --test item_edits`: clearing a title persists as cleared and partial saves do not overwrite background-extracted fields.
- `cargo test -p inkling-app --test saved_cards`: saved card titles and descriptions after SQLite reload.
- `inkling-qa run`: `detail_reader_editor_and_persistence` covers title/body editing and reload.
- `inkling-qa run`: `capture_validation_and_sqlite_persistence` covers captured note persistence; use focused source coverage when changing first-line title derivation.

## Left out

Card title fallback is display logic, not proof that the stored title exists. Use SQLite/backend tests when changing storage semantics.
