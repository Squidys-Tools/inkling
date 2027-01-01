# An item's margin note

The Inspector margin note is the person's annotation on an open non-note item. It is separate from imported notes and from the item body. Notes themselves do not show the margin-note box because their body is already the writing surface.

Typing in `inspector-margin-note` marks detail state dirty, and after typing is unchanged for about 800 ms the note autosaves. The explicit `inspector-save-note-btn` and the Inspector footer Save call the same detail save path. Saving a margin note does not overwrite title or body text that background extraction wrote after the item was opened. Writing in a sample item makes it a user item so Remove samples keeps it. Margin-note text participates in workspace search.

## User path

- Open an item that is not a Note, keep Inspector open, type in `inspector-margin-note`.
- Explicit save: `inspector-save-note-btn` or `inspector-footer-save-btn`.
- The box accepts multi-line text; Enter inserts a newline rather than submitting.

## Prove it live

Use fixture `demo`.

1. Open a non-note item and inspect `inspector-margin-note-section`. In the interactive demo, image and file rows round-trip as notes, so do not use them for this proof.
2. Type a unique phrase and do not press Save. In a manually driven session, let at least one second of real time pass before the next inspection; in the bundled batch runner there is no wait step, so use the Runtime test below for exact timing. Do not use `qa_advance_time` for this timer. For live coverage that does not wait, save explicitly or navigate away, then prove the resulting state/search in the next steps.
3. Return to the grid and search the unique phrase; inspect the item is found.
4. Reopen the item and inspect the note is still present. Persistence across process restart belongs to the Rust scenario, not this single MCP session.
5. Click `inspector-save-note-btn` after another edit and inspect toast `Saved changes.` plus no loss of title/body.
6. Open a Note item and inspect that the margin-note section is absent.
7. Import a bookmark with a note and inspect `inspector-imported` remains separate from `inspector-margin-note`.

## Automated coverage

- `cargo test -p inkling-app --test unsaved_edits`: margin-note autosave fires after typing settles, not while typing continues, and writing in a sample clears its sample marker.
- `cargo test -p inkling-app host::tests::what_was_typed_in_an_open_item_survives_quitting` covers quit-time preservation.
- `cargo test -p inkling-app --test item_edits`: saving only a margin note does not overwrite background-read title/body fields.
- `inkling-qa run`: `margin_note_search_and_file_filter` proves margin-note text is searchable.
- `inkling-qa run`: `detail_reader_editor_and_persistence` covers detail persistence.

## Left out

The footer save-state wording belongs to the main editor and is not a separate margin-note status. The margin note has no dedicated visible per-field `Saved` label in current source. The 800 ms inactivity autosave uses wall-clock time; `qa_advance_time` does not advance it. The bundled batch runner has no wait step, so exact pause timing is focused-test coverage unless the drive deliberately lets real time pass.
