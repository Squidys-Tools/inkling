# Edit an item

The detail editor edits title and body in place. Markdown is preserved rather than rewritten. The Save button becomes prominent while dirty, Ctrl/Cmd+S saves, and navigating away autosaves instead of dropping text. Saved text appears on the card, in detail after reload, and in SQLite.

## User path

- Open an item, edit `detail-title-input` or `detail-body-editor`, then click `detail-save-btn` or press Ctrl/Cmd+S.

## Prove it live

Use fixture `empty` or `demo`.

1. Create or open a note. Click `detail-body-editor`, type Markdown with brackets, links, Unicode, or the regression case being changed.
2. Inspect dirty state, click `detail-save-btn` or press Ctrl/Cmd+S, then inspect clean state and toast `Saved changes.`
3. Inspect visible card title/description and unchanged SQLite item count. Stored-content proof belongs to the reload scenarios and integration tests below because `qa_inspect_state` exposes counts, not row text.
4. Navigate Back without pressing save after a second edit; inspect that autosave did not drop it.
5. Snapshot the editor and audit.

Reload proof belongs to the automated scenarios because one MCP session cannot restart the same fixture.

## Automated coverage

- `inkling-qa run`: `detail_reader_editor_and_persistence` covers detail editing, save, and reload.
- `inkling-qa run`: `untitled_note_live_typing_save_and_reload` covers live typing in a new note.
- `inkling-qa run`: `markdown_brackets_and_autosave` covers Markdown edge cases and autosave.
- `cargo test -p inkling-app --test item_edits` and `cargo test -p inkling-app --test saved_cards` cover stored write-through.

## Left out

Spellcheck, IME composition, selection editing, and system keyboard layout behavior are host text-input integration. The harness injects text into Rune's editor, not OS keystrokes.
