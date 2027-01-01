# Reader

An article with extracted content opens in the editorial Reader when it has no PDF/video stage and is not a written note. The Reader renders the formatted article Markdown when the backend answer has arrived, otherwise the loaded plain body. The backend derives that Markdown from sanitized article HTML when it still matches the saved plain text. Paragraphs, headings, lists, links, pictures, tables, code, quotes, and footnotes keep their shape; embedded videos become outbound links because the Reader cannot play them. It shows title, source, reading time when present, selectable Markdown, embedded pictures that can be resolved locally, and external http/https links. Missing images are hidden rather than shown as broken artwork. A floating bottom bar has width segments, Edit, Save, and Trash/Restore.

Reader width choices are Narrow, Comfortable, and Wide, keyed `reader-width-Narrow`, `reader-width-Comfortable`, and `reader-width-Wide`. Bare `[` and `]` step between items only in this read-only mode; Ctrl/Cmd+[ and Ctrl/Cmd+] work in either mode. Width is a persisted preference.

Items without extracted article content can instead open on `detail-saved-page`: a post as its post card plus any added words, or another saved item with its picture, source, title, description, and body. That fallback is part of the reading surface even though it uses the normal quiet detail bar rather than the editorial floating bar.

## User path

- Open an extracted article. Toggle with `detail-reader-toggle` or the floating Edit button.
- Reader scroll: `detail-reader-scroll`. Width rows: `reader-width-<Option>`.
- Static scene keys and dossiers use `detail-article` and `site-reader`.

## Prove it live

The interactive fixture does not run extraction jobs. Its loader attaches the curated quiet-tools article Markdown in memory to the first active row whose stored kind parses as Article in SQLite card order. Seed rows can tie on time and then order by freshly generated IDs, so the visible title that receives the Markdown is not stable and usually does not semantically match it. Do not hard-code a fixture title; discovery is part of the recipe. Extraction itself remains backend coverage.

1. In the live `demo` fixture, use `qa_get_a11y` and open candidate cards in visible order by accessible name, returning with `detail-back-btn` after each miss, until `detail-reader-scroll` shows the quiet-tools Markdown. Treat absence after the active cards as fixture/harness drift, not as a title mismatch. Inspect the formatted Markdown, floating bar, and article metadata. Snapshot and audit it.
2. Click each width segment and inspect article column width changes. Snapshot dark and light states.
3. Click the floating Edit button (`detail-reader-toggle`) and inspect the editor. Click the same key again from Edit mode and inspect the return to Read mode without losing the item.
4. Run a static `detail-article` or `site-reader` snapshot and inspect typography, resolved image treatment, width control, floating bar, and link treatment.
5. When changing links, use the Runtime/static proof that only http/https links request an external open; do not let a real browser open.
6. For posts, inspect that quoted-post pictures are labeled separately from the post's own pictures in Edit mode and that only words added beyond the captured post appear under the saved post page.

## Automated coverage

- Static scenes `detail-article`, `detail-note`, `site-reader`, and `site-pdf` cover formatted reading surfaces.
- `cargo test -p inkling-app --test reader`: formatted Markdown draws headings and links rather than their raw marks.
- `cargo test -p inkling-app host::tests::an_opened_article_is_answered_with_its_shape`: the host asks for shaped article content and stores the Markdown answer.
- `cargo test -p inkling-ingest reader_markdown`: sanitized HTML conversion, kept pictures, links, footnotes, tables, video links, and rewrite protection.
- `cargo test -p inkling-app --test saved_page`: saved posts, links, videos, PDFs, files, and books open as themselves and can toggle to Edit.
- `cargo test -p inkling-app --test post_cards`: post media/quote/poll presentation.
- `cargo test -p inkling-app --test pdf_pages`: media-stage precedence and Edit transition.
- `inkling-qa run`: `detail_reader_editor_and_persistence` exercises mode and persistence state but does not prove rich article extraction or formatted rendering.
- `inkling-qa run`: `settings_persistence_roundtrip` covers persisted preferences, but sets Reader width directly rather than through the width segments.

## Left out

Real network extraction, article-image downloading, and formatted-Markdown production belong to job/backend tests. The free-form fixture has no job worker. Do not mistake plain body text in the live fixture for proof of the formatted Reader.
