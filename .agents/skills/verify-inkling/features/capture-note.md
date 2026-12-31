# Capture a note

Quick Capture's Note tab saves typed text immediately as a note card. An empty body stays in the modal with a validation error. When its optional title is empty, the first nonempty body line becomes the title, with leading `#` marks removed and an 80-character cap. Saving while a regular Pile is open also files the note there. A blank untitled note opens directly in the editor. Cancel or close leaves the unsaved Quick Capture draft in memory in current source; only a successful save resets it. The first grid cell is a separate direct input covered in [add a note or link from the grid](./add-tile.md).

## User path

- Click `sidebar-add-btn` or press Ctrl/Cmd+N.
- Quick Capture fields: optional title `capture-note-title`, body `capture-note-body`, save `capture-submit-btn`.
- Ctrl/Cmd+Shift+N or `capture-untitled-btn` creates a blank untitled note and opens it.

## Prove it live

Use fixture `empty`.

1. Press Ctrl/Cmd+N; inspect modal `Capture(Note)`.
2. Click `capture-submit-btn`; inspect that the modal is still open and `capture-validation-error` is present.
3. Click `capture-note-title`, type `QA note title`; click `capture-note-body`, type a Markdown body; click `capture-submit-btn`.
4. Inspect: modal closed, route Everything, one active and visible item, SQLite active count 1 after the persistence sink flushes, and toast `Saved note to library.` Snapshot and audit.
5. Press Ctrl/Cmd+Shift+N. Inspect: a second active item, route `Item(<new id>)`, and the detail editor. Click `detail-body-editor`, type text, click `detail-save-btn`, and inspect SQLite count 2 once the persistence sink flushes.

For active-Pile capture, first create or enter a regular Pile, then repeat step 3. The new card must be visible inside that Pile and in Everything.

## Automated coverage

- `inkling-qa run`: `capture_validation_and_sqlite_persistence` proves validation, note and quote saves, import saves, and SQLite rows.
- `inkling-qa run`: `untitled_note_live_typing_save_and_reload` proves blank-note creation, live typing, save, and reload.
- `inkling-qa run`: `adversarial_unicode_and_guards` proves Unicode, RTL, long text, and HTML-like input survive as text without execution.
- Static scene `capture` proves the modal layout and copy.

## Left out

The interactive fixture cannot reopen the same temporary SQLite library inside one MCP session. Reload proof is the Rust scenario above, not a second free-form session. Draft persistence across cancel/reopen has no dedicated automated scenario; if changing that lifecycle, prove it interactively or add one.
