# Capture a note

Quick Capture's Note tab saves typed text immediately as a note card. An empty body stays in the modal with a validation error. Saving while a regular Pile is open also files the note there. A blank untitled note opens directly in the editor. Cancel or close leaves the unsaved capture draft in memory in current source; only a successful save resets it.

## User path

- Click the add tile or `sidebar-add-btn`, or press Ctrl/Cmd+N.
- Optional title: `capture-note-title`. Body: `capture-note-body`. Save: `capture-submit-btn`.
- Ctrl/Cmd+Shift+N or `capture-untitled-btn` creates a blank untitled note and opens it.

## Prove it live

Use fixture `empty`.

1. `qa_press_key` `key: "n"`, `cmd: true`; inspect that the modal is `Capture(Note)`.
2. Click `capture-submit-btn`; inspect that the modal is still open and `capture-validation-error` is present.
3. Click `capture-note-title`, type `QA note title`; click `capture-note-body`, type a Markdown body; click `capture-submit-btn`.
4. Inspect: modal closed, route Everything, one active and visible item, SQLite active count 1, toast `Saved note to library.` Snapshot and audit.
5. Press Ctrl/Cmd+Shift+N. Inspect: a second active item, route `Item(<new id>)`, and the detail editor. Click `detail-body-editor`, type text, click `detail-save-btn`, and inspect SQLite count 2.

For active-Pile capture, first create or enter a regular Pile, then repeat step 3. The new card must be visible inside that Pile and in Everything.

## Automated coverage

- `inkling-qa run`: `capture_validation_and_sqlite_persistence` proves validation, note and quote saves, import saves, and SQLite rows.
- `inkling-qa run`: `untitled_note_live_typing_save_and_reload` proves blank-note creation, live typing, save, and reload.
- `inkling-qa run`: `adversarial_unicode_and_guards` proves Unicode, RTL, long text, and HTML-like input survive as text without execution.
- Static scene `capture` proves the modal layout and copy.

## Left out

The interactive fixture cannot reopen the same temporary SQLite library inside one MCP session. Reload proof is the Rust scenario above, not a second free-form session. Draft persistence across cancel/reopen has no dedicated automated scenario; if changing that lifecycle, prove it interactively or add one.
