# Capture a note

Quick Capture's Note tab saves typed text immediately as a note card. An empty body stays in the modal with a validation error. Saving while a regular Pile is open also files the note there. A blank untitled note opens directly in the editor.

In a populated, unsearched grid outside Trash the first cell is an add tile keyed `library-add-tile` with input `add-tile-input`. Typed text is saved on Enter as a note unless the whole trimmed text is one valid web address, in which case it is saved as a link. Shift+Enter inserts a newline without saving, Escape blurs the field while keeping its text, and a successful save clears the tile and refocuses it. The hint changes from `Or drop files anywhere` to `Enter saves · Shift+Enter new line` once text exists.

Cancel or close leaves the unsaved Quick Capture draft in memory in current source; only a successful save resets it.

## User path

- Type directly in `add-tile-input`, click `sidebar-add-btn`, or press Ctrl/Cmd+N.
- Quick Capture fields: optional title `capture-note-title`, body `capture-note-body`, save `capture-submit-btn`.
- Ctrl/Cmd+Shift+N or `capture-untitled-btn` creates a blank untitled note and opens it.

## Prove it live

Use fixture `demo` for the add tile and fixture `empty` for Quick Capture validation.

1. In `demo`, click `add-tile-input`, type `cedar`, press Shift+Enter, type `oil`, and inspect that active count has not changed. Press Enter; inspect active count up by one, the tile cleared, and a new visible note card. Snapshot and audit.
2. In the tile, enter `https://example.org/joinery` and press Enter. Inspect one more active item and a link card rather than a note. The quick card is immediate; extraction does not run in this fixture.
3. In `empty`, press Ctrl/Cmd+N; inspect modal `Capture(Note)`.
4. Click `capture-submit-btn`; inspect that the modal is still open and `capture-validation-error` is present.
5. Click `capture-note-title`, type `QA note title`; click `capture-note-body`, type a Markdown body; click `capture-submit-btn`.
6. Inspect: modal closed, route Everything, one active and visible item, SQLite active count 1, toast `Saved note to library.` Snapshot and audit.
7. Press Ctrl/Cmd+Shift+N. Inspect: a second active item, route `Item(<new id>)`, and the detail editor. Click `detail-body-editor`, type text, click `detail-save-btn`, and inspect SQLite count 2.

For active-Pile capture, first create or enter a regular Pile, then repeat the Quick Capture save. The new card must be visible inside that Pile and in Everything.

## Automated coverage

- `cargo test -p inkling-app --test add_tile`: typed text becomes a note, a URL-shaped entry becomes a link, Shift+Enter is only a newline, unsubmitted text does not save, and Escape blurs while preserving text.
- `inkling-qa run`: `capture_validation_and_sqlite_persistence` proves validation, note and quote saves, import saves, and SQLite rows.
- `inkling-qa run`: `untitled_note_live_typing_save_and_reload` proves blank-note creation, live typing, save, and reload.
- `inkling-qa run`: `adversarial_unicode_and_guards` proves Unicode, RTL, long text, and HTML-like input survive as text without execution.
- Static scene `capture` proves the modal layout and copy.

## Left out

The interactive fixture cannot reopen the same temporary SQLite library inside one MCP session. Reload proof is the Rust scenario above, not a second free-form session. Draft persistence across cancel/reopen has no dedicated automated scenario; if changing that lifecycle, prove it interactively or add one. Clipboard injection is outside MCP, so pasted files/images in the add tile are covered only by source inspection and host transport tests, not a live paste.
