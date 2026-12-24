# Similar items

An open item's Similar section lists items the library ranks as related. Status: **driven** on 2026-11-19 — populated (a uniquely-named mini-card navigates to its item view) and empty; populated again 2026-11-30 on Windows (this run's captured items got embeddings — tiles for the captured notes/quote listed, a unique tile navigated). The seeded library has no `item_embeddings` rows (no ingestion pipeline), so a fresh run shows the empty copy. The viewed item needs its own `item_embeddings` row — `searchSimilar` returns `[]` without one — so a seed item stays empty until it is itself embedded. Paths that embed an item: capturing this run's own items, editing one (`updateItem` re-enqueues `generate_embedding` on title/body/metadata changes), an `importLibrary` (every imported item), the startup backfill for stale-model and long-text rows, and — the common seed path — opening an image or PDF whose `ocr_text` is empty and has no OCR job yet, which enqueues OCR that chains into an embedding only when it finds text — a textless scan never embeds. Populating takes the viewed item's row plus at least one other embedded item; the first `generate_embedding` can download the model into the run's library, so on a networked run the section does populate. Populated again on Windows on 2026-12-12: two run-captured notes embedded, the uniquely titled `Semantic sibling` tile rendered in the other's Similar section, and clicking it opened that item's route. Redriven end to end on 2026-12-24 on the Linux instabox: the Similar tab, populated tiles and scrolling.

## Sub-features

- `similar-empty` the Similar section renders and shows "Nothing similar yet." when nothing is related.
- `similar-populated` results appear as `button "<title>"` tiles; text-kind tiles carry a kind label (`NOTE`, `ARTICLE`, …).
- Clicking a uniquely-named similar tile navigates to that item's view (driven 2026-11-19). Twin-named tiles still trip the `AMBIGUOUS_TARGET` twin guard, and keyboard `Tab`+`Enter` lands on the item view's `Close` instead — pick a unique name or don't click.

## How to get to it (user POV)

- Open an item card; choose **Similar** in the Item sections row, or scroll — Similar follows Info on the same page.

## Driving it through the app

Preconditions: seeded library. Similar results lazy-load once the section approaches the fold, and choosing the tab scrolls it in.

- **Open.** `$I command navigate to=/item/preview-article` (`The Hundred-Year Language`).
- **Go to Similar.** `$I command click control=section-similar` (the tabs are `section-info` and `section-similar`, inside `navigation "Item sections"`). Driven on the Linux box on 2026-12-05.
- **Proof.** `$I snap s1` shows `Nothing similar yet.` under Similar.

## Gotchas

- With the section off-screen its panel may not have rendered yet; the `Similar` button both scrolls to it and triggers the load. In the Windows harness the smooth scroll did not always complete on the first semantic click: Info stayed visible even after the tile existed. Click the tab again and use the visible tile or tree as the proof; a taller window only makes the evidence easier to read.
- A run with real embedding data lists tiles instead — assert presence, not order. Only the generic text tile shows a kind label: a tile with artwork is a bare `<img>` whatever its kind, and a Quote tile shows mark/title/description, so don't grep every tile for `ARTICLE:`/`NOTE:`. Text similarity returns only `article`/`url`/`note`/`quote`/`book` kinds (active items); image similarity returns only `image`. In the web preview the section can never populate — the preview client stubs `similar: () => []`, so only the empty copy exists there.
- The section's query is not invalidated by ordinary library changes: an empty result rendered before the viewed item's embedding lands stays empty until the item is remounted — close and reopen the item to force the refetch (a library replace or reconnect does invalidate it). A failed `similar` RPC renders the error text instead of `Nothing similar yet.` — read which one showed.
- After a tile click the destination item's own Similar section is unloaded again (the item body remounts, resetting `similarWanted`), so a chained hop re-triggers the load the same way.
