# Similar items

The Inspector's Similar section suggests active items related by matching kind, shared Pile membership, and overlap between the target title's words and a candidate's title/description. It does not expose AI scores or labels. Choosing a suggestion jumps directly to that item. When nothing scores, the section is omitted rather than shown as a noisy empty block.

## User path

- Open an item or select one card, then open Inspector.
- Similar rows are `inspector-similar-<item id>`.

## Prove it live

Use fixture `demo`.

1. Open an item with obvious related fixture items and Inspector.
2. Inspect `inspector-similar-list` in the accessibility tree. If the chosen item has no suggestions, choose a related pair from the fixture instead of calling the feature broken.
3. Click a similar row. Inspect route changed to that item and Inspector now describes it.
4. Snapshot and audit before and after the jump.
5. Open an isolated newly created note and inspect that an empty Similar section is omitted when nothing relates to it.

## Automated coverage

- `inkling-qa run`: `detail_prev_next_and_related_jump` covers clicking a related item and route changes.
- There are no dedicated current `inkling-app-state` tests for `similar_cards`. Scoring order and exclusion of self/archived items are not independently covered; say so when changing them.

## Left out

This list is a local heuristic UI surface, not proof of embedding-based semantic similarity. Semantic search/Trail plumbing is covered by the controlled-embedder host test named in [search](./search.md).
