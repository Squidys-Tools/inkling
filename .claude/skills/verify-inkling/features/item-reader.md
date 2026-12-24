# Item reader

A `Read` control opens a clean reading view of a url item's extracted article at `/item/<id>/read` (`pages/ReaderPage.tsx`, `reader/`). The view shows the title, a `site · author · N min read` byline whose site name is a link to the original, the article body, a closing `Saved from <site>` line with an `Open original` link, a `Back (Esc)` button top-left, and a floating controls pill over the article's lower edge carrying the `Typeface` picker and the `Text size` buttons (`reader/ReaderControls.tsx`; the pill steps out while scrolling down and returns on scroll-up, at the end, or on hover/focus-within over its spot). Status: **driven** on 2026-11-22 (item-view `Read`, document view, Typeface pick, `Larger (text size)` step to 110%, Escape exit; on 2026-11-21 on the Linux box: byline and footer links and the `Play “<title>” from YouTube` embed render — curly quotes). `Smaller (text size)` was driven on 2026-12-22 on Windows with `click control=text-size-smaller` (accepted after a `text-size-larger` step). Not driven: the controls pill's fade on scroll-down, the external navigation of the site and `Open original` links, and playing media embeds (needs the network). The reader does not remember scroll position; nothing to drive there. Redriven end to end on 2026-12-24 on the Linux instabox: Read opened the reader, its typeface selection and a text-size control were driven, and Escape left the reader.

## Sub-features

- `reader-open` `Read` on a card or in the item view opens the reading view.
- `reader-typeface` the `Typeface` combobox retypesets the article.
- `reader-exit` Escape or `Back (Esc)` returns to the page under it.

## How to get to it (user POV)

- Choose **Read** on an article card's footer (always rendered there — no hover needed), in the card's right-click menu, or open the item and choose **Read** in its Info actions (those two appear for any kind with extracted article content). Escape leaves.

## Driving it through the app

Preconditions: an item with readable content, which on the seeded library means an id in `seedArticles` (`seed-data.ts`): `seed-article-night-sky` (7 min), `seed-article-long-title`, `seed-article-woodblock`, `preview-article-image`. Other seed articles, `seed-article-bus-pass` and `preview-article` included, have no saved HTML: their reader shows only `This item has no saved article to read.`, and the card's `Read` is disabled. A freshly captured link works once `enrich_url` has run.

- **Open.** `$I command navigate to=/item/seed-article-night-sky/read`; `state.route` is that path. `$I snap <name>` shows the title, a `site · author · N min read` byline and body paragraphs, with no `Saved <date>` line (that lives on the item view's Details). From the item view, `click control=read` opens the same route; it is listed only when the item has an article to read. A card's own `Read` is `read-<id>` and is disabled when the item has no extracted article text.
- **Typeface.** `state.controls` lists `typeface` with its `value` (`quiet-classic` by default) and `options`: `quiet-classic`, `bookplate`, `print-shop`, `bold-editorial`, `statement`, `web-standard`, `casual-web` (shown as Quiet Classic … Casual Web). `$I command select control=typeface value=bookplate` sets it, and `state` reads the new `value`. Text size is `click control=text-size-larger` or `text-size-smaller`.
- **Exit.** `$I command press key=Escape` with the picker closed returns to the page under it (`/` when opened from the grid).
- **Proof.** `$I snap <name>` of the article, `link "<site>"` in the byline and `link "Open original"` after the body; after a pick the article's face changes. The choice persists in renderer `localStorage` (`reader-font-set`, `reader-text-size`), not `app_settings`. Driven through the app on the Linux box on 2026-12-05 on `seed-article-night-sky` (navigate, `Quiet Classic` → `Bookplate` by keys, Escape back to `/`), and again with `click control=read`, `select control=typeface` and `text-size-larger`.

## Gotchas

- The `Typeface` combobox opens on `click` (DoDefaultAction) or `expand` — `expand` on an open popup reports `AlreadyInState`/`not_delivered` with `retry:safe`, so re-snapshot rather than retry blindly.
- The card footer's `Read` is Article-gated — only `Article`-kind cards render it there — but the item view's Info actions and the card's right-click menu both gate on `hasArticleContent` instead, so any kind with extracted article content (a `url` item whose enrichment wrote html, a Book) shows `Read` in those two places. On any of them it is `states=disabled` when there is no extracted text, so `ref button Read` on an item view means it will open. The reader's byline `N min read` is recomputed from the sanitized text and need not equal the card's `N min` (`metadata.readingMinutes`).
- `Escape`/`Back (Esc)` is a single `history.back()` — the same step `Alt+Left` takes: opened from a card it lands on the grid, opened from the item view it lands on the item view. With no history to go back to (a fresh load straight onto the read route) it navigates to the item view instead.
- The byline's `·` separators render `"  ·  "` under `pre-wrap`, so the accessible text can carry doubled spaces around the `·` — don't exact-match `site · author · N min read`.
