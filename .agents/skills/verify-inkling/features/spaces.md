# Spaces: Piles and Trails

A regular Space is a Pile, filled by hand. A smart Space is a Trail, a saved search and optional kind filter. The New Space kind picker has no Post choice in current source. Users create, rename, recolor, reorder, and delete Spaces. Delete is immediate and can be undone from the toast; current source does not ask first.

Items can be filed in Piles from the card menu, selection bar, drag-and-drop, Inspector, Shuffle, or capture in the open Pile. A non-empty search outside Trash offers Save as Trail; accepting it opens New Space with the query filled, and creating the Trail returns to the library with the search field cleared. Trails are ranked saved searches capped at 200 items per page. They can use semantic matching, color-only image matching, or visual photo subjects when the embedding models have indexed content.

A Trail's search is edited where it is shown. Enter, clicking away, or navigating away saves it; Escape restores the saved query. Clearing the edit to empty does not erase the existing search. Inside an open Trail, the card menu can remove an item from that Trail without deleting it; Undo or the Add back row elsewhere reverses the exclusion. Exclusions survive deleting and undoing the Trail itself.

## User path

- Sidebar plus buttons open New Space: `sidebar-new-space-btn` preselects Pile and `sidebar-new-trail-btn` preselects Trail.
- Search result row: `save-as-trail-btn`.
- Name: `new-space-name-input`; kind: `space-kind-Regular` or `space-kind-Smart`; color: `space-color-<Color>`.
- Trail query: `new-space-smart-text`; kind chips: `smart-kind-Any`, `smart-kind-Article`, `smart-kind-Note`, `smart-kind-Quote`, `smart-kind-Image`, `smart-kind-PDF`, `smart-kind-Book`, `smart-kind-Video`, and `smart-kind-File`.
- Pile header controls include `space-rename-input`, `space-rename-btn`, `space-delete-btn`, and `space-bar-color-<Color>`.
- Trail query edit: `space-query-input`, `space-query-save-btn`, and matching count `space-query-matching`.
- Sidebar context menu: `space-menu-shuffle` for a scoped Shuffle, plus conditional `space-menu-up` and `space-menu-down`.

## Prove it live

Use fixture `demo` for existing Spaces and `empty` for creation validation.

1. In `empty`, open New Space. Submit empty and inspect validation.
2. Create a regular Pile with a name and color. Inspect route `Space(<id>)`, sidebar row, SQLite Spaces count, and success toast.
3. Create a smart Trail with no query or kind and inspect validation. Then choose `smart-kind-Note` or type a query, save, and inspect matching cards.
4. In `demo`, type a search, click `save-as-trail-btn`, inspect the Trail form's query prefilled, create it, and inspect the search field is clear and the new Trail open.
5. Open a regular Pile. Rename it and change color. Inspect visible state and unchanged SQLite Space count; value persistence belongs to the Rust scenario because `qa_inspect_state` exposes counts, not row contents.
6. File a card through Inspector `inspector-space-<id>` or drag it onto `nav-space-<id>`; inspect membership. The Inspector row is a toggle, while repeating the drag neither duplicates nor removes membership.
7. Edit a Trail query in `space-query-input`, apply it with Enter or `space-query-save-btn`, and inspect live visible membership. Type another value and press Escape; inspect the saved query returns. Empty input must not erase the saved query.
8. Inside a Trail, remove a card through `card-menu-trail-remove`; inspect it leaves the Trail but remains active. Use the filing Undo or `card-menu-trail-add-<trail id>` elsewhere and inspect it returns.
9. Reorder rows by drag, menu `space-menu-up/down`, or Alt+arrow keys. Verify Piles and Trails never mix ordering groups.
10. Delete a disposable Pile, inspect immediate removal, toast Undo, restoration, memberships, and SQLite state. Do not delete fixture Trails needed for later steps.

## Automated coverage

- `cargo test -p inkling-app --test trails`: Save as Trail prefill, removal/exclusion, Undo, Add back, deletion restore preserving exclusions, Enter/blur/navigation save, Escape cancel, and empty input not erasing the saved search.
- `cargo test -p inkling-app --test arrange`: drag/menu/keyboard reordering and kind separation.
- `cargo test -p inkling-app --test pick_bar`: selection-bar filing and batch-only Undo.
- `inkling-qa run`: `spaces_and_inspector_assignment` covers blank-name validation, regular Pile creation persistence, and clicking an Inspector membership row. It does not assert the resulting membership, so drag/Inspector filing still needs live or focused proof when changed.
- `inkling-qa run`: `space_rename_recolor_delete_and_reload` covers editing and persistence.
- `inkling-qa run`: `smart_trail_live_query_edit_and_reload` covers live query behavior.
- `inkling-qa run`: `undo_pile_delete_and_memberships` covers deletion undo.
- `inkling-qa run`: `adversarial_unicode_and_guards` covers duplicate-name and empty-Trail validation.
- `cargo test -p inkling-search`: smart-space ranking, pagination, semantic/color/photo-subject matching, exclusions, and caps.

## Left out

Interactive fixture IDs regenerate every session. Discover Space IDs in the current run before clicking `nav-space-<id>` or `inspector-space-<id>`. The free-form SQLite sink does not answer ranked Trail queries, so semantic/photo Trails are backend and controlled-embedder coverage rather than live fixture proof.
