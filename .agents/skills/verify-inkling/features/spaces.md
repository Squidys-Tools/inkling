# Spaces: Piles

A Space is a Pile, filled by hand. Users create, rename, recolor, reorder, and delete them. Delete is immediate and can be undone from the toast; current source does not ask first.

Items can be filed in Piles from the card menu, selection bar, drag-and-drop, Inspector, Shuffle, or capture in the open Pile.

Trails, the saved searches of earlier versions, no longer exist. One found in an older library or backup becomes a Pile of what it matched when the app starts or the backup is restored.

## User path

- The sidebar plus button opens New Pile: `sidebar-new-space-btn`.
- Name: `new-space-name-input`; color: `space-color-<Color>`.
- Pile header controls include `space-rename-input`, `space-rename-btn`, `space-delete-btn`, and `space-bar-color-<Color>`.
- Sidebar context menu: `space-menu-shuffle` for a scoped Shuffle, plus conditional `space-menu-up` and `space-menu-down`.

## Prove it live

Use fixture `demo` for existing Spaces and `empty` for creation validation.

1. In `empty`, open New Pile. Submit empty and inspect validation.
2. Create a Pile with a name and color. Inspect route `Space(<id>)`, sidebar row, SQLite Spaces count, and success toast.
3. Open a Pile. Rename it and change color. Inspect visible state and unchanged SQLite Space count; value persistence belongs to the Rust scenario because `qa_inspect_state` exposes counts, not row contents.
4. File a card through Inspector `inspector-space-<id>` or drag it onto `nav-space-<id>`; inspect membership. The Inspector row is a toggle, while repeating the drag neither duplicates nor removes membership.
5. Reorder rows by drag, menu `space-menu-up/down`, or Alt+arrow keys.
6. Delete a disposable Pile, inspect immediate removal, toast Undo, restoration, memberships, and SQLite state.

## Automated coverage

- `cargo test -p inkling-app --test arrange`: drag/menu/keyboard reordering.
- `cargo test -p inkling-app --test pick_bar`: selection-bar filing and batch-only Undo.
- `inkling-qa run`: `spaces_and_inspector_assignment` covers blank-name validation, Pile creation persistence, and clicking an Inspector membership row. It does not assert the resulting membership, so drag/Inspector filing still needs live or focused proof when changed.
- `inkling-qa run`: `space_rename_recolor_delete_and_reload` covers editing and persistence.
- `inkling-qa run`: `undo_pile_delete_and_memberships` covers deletion undo.
- `inkling-qa run`: `adversarial_unicode_and_guards` covers duplicate-name and blank-name validation.
- `cargo test -p inkling-search`: what an old Trail finds as it becomes a Pile, by words, kind, meaning, and photo subject, and its exclusions.
- `cargo test -p inkling-app host::tests::trails_open_as_piles_from_the_library_and_from_a_backup`: old Trails on start and on restore.

## Left out

Interactive fixture IDs regenerate every session. Discover Space IDs in the current run before clicking `nav-space-<id>` or `inspector-space-<id>`.
