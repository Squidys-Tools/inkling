# Reader

Items with extracted article content can switch between Edit and a minimal editorial Reader. Reader renders Markdown as selectable reading text, shows title and source metadata, and offers Narrow, Comfortable, and Wide measure controls in a floating bar. Reader mode does not show the normal stage's source actions or Previous/Next controls in current source. The width preference persists.

## User path

- Open an article-like item with article content.
- `detail-reader-toggle` switches Read/Edit.
- Width segments are `reader-width-Narrow`, `reader-width-Comfortable`, and `reader-width-Wide`.

## Prove it live

The interactive demo fixture attaches the curated article Markdown to its first active article, `Tools for Quiet Thought: Designing Software That Stays Out of the Way`. Use that item for live proof; use static/detail scenes for presentation.

1. Open `Tools for Quiet Thought: Designing Software That Stays Out of the Way` by accessible name and confirm Reader or the `detail-reader-toggle` is present.
2. Click `detail-reader-toggle`. Inspect Reader layout, Markdown content, and floating bar. Snapshot and audit.
3. Click each width segment and inspect the article column width changes. Snapshot one.
4. Return to Edit and inspect the editor/body preserved.
5. If changing width persistence, rely on the settings persistence scenario because free-form MCP cannot restart the fixture.

## Automated coverage

- `inkling-qa run`: `detail_reader_editor_and_persistence` opens detail, clicks `detail-reader-toggle` once, saves, and proves persistence. It does not assert Reader rendering, width controls, or the return trip to Edit.
- Static scenes `detail-article` and `detail-note` cover the editor/stage rendering, not Reader mode; there is no current static Reader scene.
- `inkling-qa run`: `settings_persistence_roundtrip` covers persisted preferences, but sets Reader width directly rather than through the width segments.

## Left out

Reader content quality depends on backend extraction/decrufting. Use `inkling-ingest` and `inkling-decruft` tests for HTML extraction quality.
