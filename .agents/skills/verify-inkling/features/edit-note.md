# Edit an item

Detail Edit mode has a title input, a body editor, the item kind, a live word count, and a save-status readout whose text is exactly `Saved` or `Unsaved`. That readout has no stable key in current source. `detail-save-btn` and Ctrl/Cmd+S save immediately. Navigating away, closing detail, or closing the window autosaves dirty title/body edits.

Only fields changed since the item loaded are written back. This matters because background extraction can finish after the editor opened: saving a margin note or title must not erase a body or title the reader job wrote meanwhile.

A note that round-trips exactly through the supported Markdown subset opens in a rich formatted editor while remaining Markdown underneath. Typing Markdown shortcuts can format text as it is typed; pasted or undone text is left as written. Notes over 100,000 bytes, notes containing carriage returns or image syntax, language-tagged fences, or unsupported Markdown fall back to plain Markdown editing so the editor never rewrites what the user did not touch. In Read mode the note renders as `detail-note-page`; a repeated first `# title` heading is hidden when it exactly matches the card title, typed line breaks are preserved, only http/https links open externally, and task checkboxes save immediately when toggled.

## User path

- Open an item, click `detail-reader-toggle` when it starts in Read mode, type in `detail-title-input` or `detail-body-editor`.
- Save with `detail-save-btn` or Ctrl/Cmd+S. The footer readout changes between `Unsaved` and `Saved`.
- Empty notes open directly in the editor; written notes open in Read mode first.

## Prove it live

Use fixture `demo` or `empty`.

1. Open a note. If it opens on `detail-note-page`, click `detail-reader-toggle` and inspect `detail-body-editor`.
2. Type in `detail-title-input`; inspect `Unsaved` and the emphasized Save button.
3. Press Ctrl/Cmd+S; inspect `Saved`, toast `Saved changes.`, and the card title updated in the grid after Back.
4. Type body text, do not press Save, click Back, and inspect the note card description updates: navigation autosaved it.
5. In an empty fixture, press Ctrl/Cmd+Shift+N, type body text, and save. Inspect the direct untitled note remains a Note; first-line title derivation belongs to Quick Capture Note, not this blank editor path.
6. For rich Markdown, use the focused Runtime test when changing formatting. Free-form typing can prove the editor accepts text, but not every caret/IME input cause.
7. Snapshot and audit the editor in dark and light themes.

## Automated coverage

- `cargo test -p inkling-app --test rich_note`: rich editing stays Markdown, typed shortcuts format only typed input, undo can restore typed shortcut text, and unsupported Markdown uses plain editing.
- `cargo test -p inkling-app --test note_page`: written notes open as pages, empty notes open in the editor, and task checkboxes update Markdown immediately without leaving the item dirty.
- `cargo test -p inkling-app --test item_edits`: saving one field does not overwrite background-read title/body, and clearing a title persists as cleared. `cargo test -p inkling-app --test saved_cards` covers stored write-through.
- `cargo test -p inkling-app host::tests::what_was_typed_in_an_open_item_survives_quitting` covers quit-time preservation.
- `cargo test -p inkling-app --test unsaved_edits`: margin-note autosave timing; it is not body-editor autosave-after-pause coverage.
- `inkling-qa run`: `detail_reader_editor_and_persistence` covers detail editing and reload.
- `inkling-qa run`: `markdown_brackets_and_autosave` covers Markdown edge input and autosave.
- `inkling-qa run`: `untitled_note_live_typing_save_and_reload` covers blank-note typing and reload.

## Left out

The interactive fixture cannot reopen the same SQLite library in one MCP process. Persistence reload proof is Rust scenario coverage. `detail_dirty` is internal state; use the visible `Saved`/`Unsaved` readout and card/body effects rather than asking MCP for internals. Spellcheck, IME composition, selection replacement, paste commands, undo behavior, and system keyboard layouts depend on host text-input paths that free-form MCP does not fully reproduce; use focused Runtime coverage when changing rich input handling rather than claiming complete free-form proof. Body editing does not use the 800 ms margin-note autosave timer; prove navigation or quit saving when changing that lifecycle.
