# Trash and restore

Move to Trash archives active items and shows a toast with Undo. Undo restores exactly the item or items named by that toast. Restore returns items to active scope with a plain toast and has no inverse Undo. In Trash, card date lines use the trashing/write time and read `Trashed ...`; active cards use their saved time.

Trash shows archived items with Restore, Restore all, and Empty Trash. Restore all restores every archived item regardless of the kind filter currently narrowing visible rows. Empty Trash and Delete forever ask first; cancelling leaves rows intact, confirming removes them permanently. Permanent deletion cannot be undone. A single archived card also has Delete permanently in its card menu.

## User path

- Detail `detail-archive-btn`, quick preview `quick-preview-trash-btn`, card menu `card-menu-archive`, or selection `selection-archive-btn` moves items to Trash or restores them.
- Delete or Backspace on the grid/detail also trashes the focused or selected items where text input does not own the key.
- Sidebar `nav-trash` opens Trash.
- Trash controls: `trash-restore-all-btn`, `trash-empty-btn`, `confirm-delete-cancel-btn`, `confirm-delete-btn`.
- Undo is `toast-action-btn` while the toast is visible.
- One archived card's menu has `card-menu-delete` for permanent deletion.

## Prove it live

Use fixture `demo`.

1. Open an active card, click `detail-archive-btn`, inspect active count down, archived count up, detail closing, and toast `Moved item to Trash.` with Undo.
2. Click `toast-action-btn`; inspect active count restored and the item no longer archived.
3. Archive it again, open Trash with `nav-trash`, inspect the card visible there and its `Trashed ...` date line, open or select it, use Restore, and inspect active count restored.
4. Archive two cards, open Trash, click Restore all, inspect archived count falling.
5. For permanent delete, use the Rust integration test unless the recipe is explicitly about the modal. If driving it, cancel first, inspect rows unchanged, then confirm only in the disposable fixture.
6. Snapshot and audit Trash before permanent deletion.

## Automated coverage

- `cargo test -p inkling-app --test item_keys`: keyboard Delete/Backspace trashing and Undo restoring.
- `cargo test -p inkling-app --test shuffle`: Shuffle trashing advances and Undo brings the item back.
- `inkling-qa run`: `multiselect_shuffle_and_trash_lifecycle` covers Shuffle with Trash. `trash_restore_all_and_delete_forever` covers Restore all and permanent deletion.
- `cargo test -p inkling-qa --test permanent_delete`: real SQLite-backed proof that Empty Trash asks, cancel preserves rows, and confirm removes them.
- `cargo test -p inkling-app --test trash`: the Trash header counts everything in Trash while a kind filter narrows visible rows. It does not cover archive/restore transitions.

## Left out

Toast timing depends on frames. Advance time or inspect promptly. SQLite writes are queued through the persistence sink, so inspect counts again after a later step before treating them as stored proof. Permanent deletion is irreversible even in a fixture, so keep confirmation proof in disposable test libraries only. Space deletion Undo is separate coverage in [spaces](./spaces.md).
