# Search

The search pill scopes to Everything, the open Pile or Trail, or Trash. Typing first filters the cards already in memory by title, description, source, OCR, body, article, margin note, and imported metadata. The backend answer can then reorder and add matches found by FTS and meaning; those answers are one page long, so imported metadata is still matched locally. Clear search restores the grid. Kind chips narrow the current scope. There is no separate Post chip; posts match Articles. Empty states offer a way back.

Full backend search is quiet intelligence: no AI label or score appears. When the embedding model is ready, word and meaning results are fused. A color word ranks items whose measured dominant colors fit and, when the query is only color words, can bring in pictures that show those colors. Photo-subject searches can append images whose picture embeddings match what was asked for after word/semantic matches. Instant keystroke search does not run embeddings or color scans.

A nonempty ordinary search outside Trash offers Save as Trail with `save-as-trail-btn`; Trash searches do not. A leading `>` is command mode instead.

## User path

- Click the search pill or press Ctrl/Cmd+K, type in `search-input`, clear with `search-clear-btn` or Escape. When the field owns the first Escape, that press leaves the text unchanged and a second clears it.
- Kind chips are `filter-chip-<KindFilter>` with labels `Filter by <kind>`.
- A result row offers `save-as-trail-btn`; command mode is a leading `>` and belongs to [command-mode](./command-mode.md).

## Prove it live

Use fixture `demo`.

1. Focus search with Ctrl/Cmd+K and type `Bringhurst`. Inspect one visible card.
2. Replace it with `zzzz-no-match-999`. Inspect zero visible cards, the empty state, and `save-as-trail-btn` outside Trash.
3. Click `empty-clear-search`; inspect the full count restored.
4. Click `filter-chip-Quote`; inspect only quote-kind cards. Click `filter-chip-All` to restore; clicking the active kind chip again does not clear it in current source.
5. Snapshot and audit both populated and empty states.
6. Repeat inside a regular Pile or Trash when changing scope logic.

For imported metadata, search a tag or words from an imported note after running the bookmark-import coverage. Do not use the interactive fixture to claim semantic, color, or photo ranking: its SQLite sink does not answer ranked backend queries.

## Automated coverage

- `inkling-qa run`: `demo_navigation_search_and_filters` covers matching, zero-result recovery, and kind chips.
- `inkling-qa run`: `margin_note_search_and_file_filter` covers margin-note search, clearing focus, and file-filter recovery.
- `cargo test -p inkling-qa --test link_import`: imported folder/tag/note metadata participates in search after restart.
- `cargo test -p inkling-app host::tests::searches_and_trails_find_a_note_by_meaning`: semantic search, Similar, and smart Trail matching through a controlled embedder.
- `cargo test -p inkling-search`: hybrid lexical/semantic fusion, color ranking and color-only inclusion, photo-subject appending, instant-search limits, and FTS hardening.
- `cargo test -p inkling-app --test trails`: saving a search as a Trail.
- `inkling-qa run`: `smart_trail_live_query_edit_and_reload` covers search-backed Trails.

## Left out

The interactive fixture does not run the embedding job worker, so semantic ranking quality, photo subject quality, color extraction quality, and model download/inference are not proven live. FTS/tokenization edge cases belong in `inkling-search` tests.
