# Item reader

A `Read` control opens a clean reading view of a url item's extracted article at `/item/<id>/read` (`pages/ReaderPage.tsx`, `reader/`). The view shows the title, a `site · author · N min read` byline whose site name is a link to the original, the article body, a closing `Saved from <site>` line with an `Open original` link, a `Back (Esc)` button top-left, and a floating controls pill over the article's lower edge carrying the `Typeface` picker and the `Text size` buttons (`reader/ReaderControls.tsx`; the pill steps out while scrolling down and returns on scroll-up, at the end, or on hover/focus-within over its spot). Status: **driven** on 2026-11-22 (item-view `Read`, document view, Typeface pick, `Larger (text size)` step to 110%, Escape exit; on 2026-11-21 on the Linux box: byline and footer links and the `Play “<title>” from YouTube` embed render — curly quotes). Not driven: the controls pill's fade on scroll-down, the external navigation of the site and `Open original` links, `Smaller (text size)`, and playing media embeds (needs the network). The reader does not remember scroll position; nothing to drive there.

## Sub-features

- `reader-open` `Read` on a card or in the item view opens the reading view.
- `reader-typeface` the `Typeface` combobox retypesets the article.
- `reader-exit` Escape or `Back (Esc)` returns to the page under it.

## How to get to it (user POV)

- Choose **Read** on an article card's footer (always rendered there — no hover needed), in the card's right-click menu, or open the item and choose **Read** in its Info actions (those two appear for any kind with extracted article content). Escape leaves.

## Driving it through the app

Preconditions: an item with readable content; the card's `Read` is disabled when there is nothing to read (seen on an unextracted seed article). A freshly captured link works once `enrich_url` has run. `seed-article-bus-pass` reads on the seeded library.

- **Open.** `$I command navigate to=/item/seed-article-bus-pass/read`; `state.route` is that path. `$I snap` shows the title, a `site · author · N min read` byline and body paragraphs, with no `Saved <date>` line (that lives on the item view's Details).
- **Exit.** `$I command press key=Escape` returns to the page under it (`/` when opened from the grid).
- **Typeface.** The `Typeface` picker has no named action yet: `$I ad expand "$($I ref combobox Typeface)"` (the accessible name is `Typeface`), then pick an `option "<name>"`. Options below the fold are `states=offscreen` and refuse a semantic click; the open list takes arrow keys: `$I command press key=ArrowDown`, then `press key=Enter`. The picked `option` gains `selected`; `Quiet Classic` is the default. On Linux the open list is a `menu` of `menuitem`s. The full list: Quiet Classic, Bookplate, Print Shop, Bold Editorial, Statement, Web Standard, Casual Web.
- **Proof.** `$I snap` of the article, `link "<site>"` in the byline and `link "Open original"` after the body; after a pick the article's face changes. The choice persists in renderer `localStorage` (`reader-font-set`, `reader-text-size`), not `app_settings`. Driven through the app on the Linux box on 2026-12-05 (navigate, a Typeface pick by keys, Escape).

## Gotchas

- The `Typeface` combobox opens on `click` (DoDefaultAction) or `expand` — `expand` on an open popup reports `AlreadyInState`/`not_delivered` with `retry:safe`, so re-snapshot rather than retry blindly.
- The card footer's `Read` is Article-gated — only `Article`-kind cards render it there — but the item view's Info actions and the card's right-click menu both gate on `hasArticleContent` instead, so any kind with extracted article content (a `url` item whose enrichment wrote html, a Book) shows `Read` in those two places. On any of them it is `states=disabled` when there is no extracted text, so `ref button Read` on an item view means it will open. The reader's byline `N min read` is recomputed from the sanitized text and need not equal the card's `N min` (`metadata.readingMinutes`).
- `Escape`/`Back (Esc)` is a single `history.back()` — the same step `Alt+Left` takes: opened from a card it lands on the grid, opened from the item view it lands on the item view. With no history to go back to (a fresh load straight onto the read route) it navigates to the item view instead.
- The byline's `·` separators render `"  ·  "` under `pre-wrap`, so the accessible text can carry doubled spaces around the `·` — don't exact-match `site · author · N min read`.
