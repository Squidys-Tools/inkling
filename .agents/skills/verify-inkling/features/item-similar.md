# Similar items

The Inspector's Similar section shows up to four other active cards related to the open or selected item. It is quiet intelligence: no embedding label, score, or model name appears.

When the embedded backend is available, opening an item requests similarity after pending writes flush. Image similarity is tried first; text similarity is used only when image similarity returns an empty successful result. A backend error leaves the local fallback in place rather than replacing it with an empty panel. Without a backend answer, the fallback ranks cards sharing a regular Pile, kind, or title words with the current item. Archived cards and the item itself are excluded. Clicking a row opens that item.

## User path

- Open an item or select one card with Inspector visible.
- Section/list keys: `inspector-similar-wrap`, `inspector-similar-list`, `inspector-similar-<item id>`.

## Prove it live

Use fixture `demo` for fallback behavior.

1. Open an item and inspect whether `inspector-similar-wrap` appears.
2. Compare rows with same-Pile, same-kind, and title-word expectations from the visible demo data. Do not expect embedding-quality ordering in this fixture.
3. Click `inspector-similar-<id>` for a current-session ID. Inspect detail moves to that item.
4. Open Trash-only or unrelated items and inspect that the section can be absent; absence is valid when there are no related active cards.
5. Archive one related item in the disposable fixture and inspect it disappears from fallback candidates.
6. When changing backend similarity, run the controlled-embedder host test below rather than inferring ranking from the interactive fixture.

## Automated coverage

- `cargo test -p inkling-app host::tests::searches_and_trails_find_a_note_by_meaning`: controlled semantic search/Similar plumbing. It exercises a text answer after an empty image result, but does not prove image preference when both image and text matches exist.
- The image-first/text-when-empty preference is implemented in `crates/inkling-app/src/host/sink.rs` but has no dedicated current positive integration test. Add or run focused backend coverage when changing that branch; do not cite nonexistent test names.
- There are no dedicated current `inkling-app-state` tests for the local `similar_cards` fallback. Scoring order and exclusion of self/archived items are not independently covered; say so when changing them.
- `inkling-qa run`: `detail_prev_next_and_related_jump` covers clicking a Similar row and moving through detail.

## Left out

The free-form fixture has no embedding worker or live backend answer, so it proves fallback/click behavior only. Model quality, embedding freshness, and exact ranking are backend/AI evaluation, not visual QA.
