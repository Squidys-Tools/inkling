# Trash and restore

Move to Trash archives active items and leaves a plain confirmation toast; current source does not offer Undo for item trashing. Trash shows archived items with Restore, Restore all, and Empty Trash. Restore returns items to active scope. Empty Trash and Delete forever ask first; cancelling leaves rows intact, confirming removes them permanently.

## User path

- Detail `detail-archive-btn` or selection `selection-archive-btn` moves items to Trash or restores them.
- Sidebar `nav-trash` opens Trash.
- Trash controls: `trash-restore-all-btn`, `trash-empty-btn`, `confirm-delete-cancel-btn`, `confirm-delete-btn`.

## Prove it live

Use fixture `demo`.

1. Open an active card, click `detail-archive-btn`, inspect active count down, archived count up, detail closing, and toast `Moved item to Trash.`
2. Open Trash with `nav-trash`, inspect the card visible there, open or select it, use Restore, and inspect active count restored.
3. Archive two cards, open Trash, click Restore all, inspect archived count falling.
4. For permanent delete, use the Rust integration test unless the recipe is explicitly about the modal. If driving it, cancel first, inspect rows unchanged, then confirm only in the disposable fixture.
5. Snapshot and audit Trash before permanent deletion.

## Automated coverage

- `inkling-qa run`: `multiselect_shuffle_and_trash_lifecycle` covers Shuffle movement and Empty Trash despite its broader name. `trash_restore_all_and_delete_forever` covers Restore all and permanent deletion.
- `cargo test -p inkling-qa --test permanent_delete`: real SQLite-backed proof that Empty Trash asks, cancel preserves rows, and confirm removes them.
- `cargo test -p inkling-app --test trash`: the Trash header counts everything in Trash while a kind filter narrows visible rows. It does not cover archive/restore transitions.

## Left out

Toast timing depends on frames. Advance time or inspect promptly. Permanent deletion is irreversible even in a fixture, so keep confirmation proof in disposable test libraries only. Item trashing has no current Undo action; only Space deletion has Undo coverage.
