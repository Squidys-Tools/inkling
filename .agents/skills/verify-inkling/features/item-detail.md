# Item detail

Opening a card enters a dedicated item detail stage. Back returns to the library. Previous and Next step through the current item list in the normal stage. Its quiet bar exposes source actions, Read/Edit when article content exists, Save, Trash/Restore, and Delete forever for archived items. Reader mode replaces that bar with a simpler Back row plus a floating width/edit/save/trash bar. A missing item shows a recovery state with a way back.

## User path

- Click `card-<id>` or press Enter on a focused card.
- Controls: `detail-back-btn`, `detail-prev-btn`, `detail-next-btn`, `detail-reader-toggle`, `detail-save-btn`, `detail-archive-btn`, `detail-delete-forever-btn`.

## Prove it live

Use fixture `demo`.

1. Click a card by accessible name. Inspect route `Item(<id>)`, detail root, correct title/kind, and audit.
2. Click Next and Previous; inspect route changes and correct adjacent order.
3. Click Back; inspect the prior grid route restored.
4. Open a link-bearing item, inspect source actions and kind-specific stage. Use the Rust source-action test rather than allowing a real browser/file manager to open.
5. Archive the item and inspect detail closing, active counts falling, and the plain toast. Open it from Trash, inspect `detail-archive-btn` reading Restore, click it, and inspect active state restored. Delete forever is covered by the permanent-delete integration test.
6. Do not navigate to a nonsense `item:<id>`: current `open_item` ignores missing IDs, so free-form MCP cannot reach the recovery state that way. If changing that fallback, prove it with a focused Rust Runtime state test and record the coverage gap honestly.

## Automated coverage

- `inkling-qa run`: `detail_prev_next_and_related_jump` covers adjacent navigation.
- `inkling-qa run`: `detail_reader_editor_and_persistence` covers detail structure and editing.
- `cargo test -p inkling-app --test source_actions` covers open/copy/show source requests.
- `cargo test -p inkling-qa --test permanent_delete` covers delete confirmation.

## Left out

Opening the OS browser or file manager is captured as a request in tests and is not executed against the user's machine.
