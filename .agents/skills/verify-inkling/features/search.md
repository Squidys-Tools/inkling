# Search

The search pill scopes to Everything, the open Pile or Trail, or Trash. Typing filters instantly by local text and metadata. Clear search restores the grid. Kind chips narrow the current scope. There is no separate Post chip; posts match Articles. Empty states offer a way back. Semantic search can find by meaning when the embedding worker has indexed content, but stays invisible in the UI.

## User path

- Click the search pill or press Ctrl/Cmd+K, type in `search-input`, clear with `search-clear-btn` or Escape.
- Kind chips are `filter-chip-<KindFilter>` with labels `Filter by <kind>`.
- A leading `>` is command mode and belongs to [command-mode](./command-mode.md).

## Prove it live

Use fixture `demo`.

1. Focus search with Ctrl/Cmd+K and type `Bringhurst`. Inspect one visible card.
2. Replace it with `zzzz-no-match-999`. Inspect zero visible cards and the empty state.
3. Click `empty-clear-search`; inspect the full count restored.
4. Click `filter-chip-Quote`; inspect only quote-kind cards. Click `filter-chip-All` to restore; clicking the active kind chip again does not clear it in current source.
5. Snapshot and audit both populated and empty states.
6. Repeat inside a regular Pile or Trash when changing scope logic.

For imported metadata, search a tag or words from an imported note after running the bookmark-import coverage.

## Automated coverage

- `inkling-qa run`: `demo_navigation_search_and_filters` covers matching, zero-result recovery, and kind chips.
- `inkling-qa run`: `margin_note_search_and_file_filter` covers margin-note search, clearing focus, and file-filter recovery.
- `cargo test -p inkling-qa --test link_import`: imported folder/tag/note metadata participates in search after restart.
- `cargo test -p inkling-app host::tests::searches_and_trails_find_a_note_by_meaning`: semantic search and smart Trail matching through a controlled embedder.
- `inkling-qa run`: `smart_trail_live_query_edit_and_reload` covers search-backed Trails.

## Left out

The interactive fixture does not run the embedding job worker, so semantic ranking quality and model download/inference are not proven live. FTS/tokenization edge cases belong in `inkling-search` tests.
