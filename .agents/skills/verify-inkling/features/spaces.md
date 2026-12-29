# Spaces: Piles and Trails

A regular Space is a Pile, filled by hand. A smart Space is a Trail, a saved query and optional kind filter. The New Space kind picker has no Post choice in current source. Users create, rename, recolor, reorder, and delete Spaces. Delete is immediate and can be undone from the toast; current source does not ask first. Items can be filed in Piles from the card menu, drag-and-drop, Inspector, or capture in the open Pile. Trails update live when their query is edited.

## User path

- Sidebar plus buttons open New Space: `sidebar-new-space-btn` preselects Pile and `sidebar-new-trail-btn` preselects Trail.
- Name: `new-space-name-input`; kind: `space-kind-Regular` or `space-kind-Smart`; color: `space-color-<Color>`.
- Trail query: `new-space-smart-text`; kind chips: `smart-kind-Any`, `smart-kind-Article`, `smart-kind-Note`, `smart-kind-Quote`, `smart-kind-Image`, `smart-kind-PDF`, `smart-kind-Book`, `smart-kind-Video`, and `smart-kind-File`.
- Pile header controls include `space-rename-input`, `space-rename-btn`, `space-delete-btn`, and `space-bar-color-<Color>`.
- Smart query edit: `space-query-input`, `space-query-save-btn`.

## Prove it live

Use fixture `demo` for existing Spaces and `empty` for creation validation.

1. In `empty`, open New Space. Submit empty and inspect validation.
2. Create a regular Pile with a name and color. Inspect route `Space(<id>)`, sidebar row, SQLite Spaces count, and success toast.
3. Create a smart Trail with no query or kind and inspect validation. Then choose `smart-kind-Note` or type a query, save, and inspect matching cards.
4. In `demo`, open a regular Pile. Rename it and change color. Inspect visible state and unchanged SQLite Space count; value persistence belongs to the Rust scenario because `qa_inspect_state` exposes counts, not row contents.
5. File a card through Inspector `inspector-space-<id>` or drag it onto `nav-space-<id>`; inspect membership. Repeat and verify no duplicate.
6. Edit a Trail query in `space-query-input`, apply it, and inspect live visible membership. Reload proof belongs to the Rust scenario.
7. Reorder rows by drag, menu `space-menu-up/down`, or Alt+arrow keys. Verify Piles and Trails never mix ordering groups.
8. Delete a disposable Pile, inspect immediate removal, toast Undo, restoration, memberships, and SQLite state. Do not delete fixture Trails needed for later steps.

## Automated coverage

- `inkling-qa run`: `spaces_and_inspector_assignment` covers blank-name validation, regular Pile creation persistence, and clicking an Inspector membership row. It does not assert the resulting membership, so drag/Inspector filing still needs live or focused proof when changed.
- `inkling-qa run`: `space_rename_recolor_delete_and_reload` covers editing and persistence.
- `inkling-qa run`: `smart_trail_live_query_edit_and_reload` covers live query behavior.
- `inkling-qa run`: `undo_pile_delete_and_memberships` covers deletion undo.
- `inkling-qa run`: `adversarial_unicode_and_guards` covers duplicate-name and empty-Trail validation.
- `cargo test -p inkling-app --test arrange`: drag/menu/keyboard reordering and kind separation.

## Left out

Interactive fixture IDs regenerate every session. Discover Space IDs in the current run before clicking `nav-space-<id>` or `inspector-space-<id>`.
