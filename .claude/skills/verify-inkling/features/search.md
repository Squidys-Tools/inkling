# Search

Search narrows the library to items matching a query, shows an empty state with Clear search when nothing matches, and can save the query as a Smart Space. Status: **driven** on 2026-11-19 (query narrows, empty state + Clear search, Save as Space persists `kind='smart'`); typo tolerance driven 2026-11-30 on Windows (`hundread` matched `The Hundred-Year Language`). The `/` shortcut focuses the same field through `$I press slash` (the SendKeys fallback — `ad press` has no `/` key name on Windows).

## Sub-features

- `search-focus` Ctrl+K focuses the search field.
- `search-match` shows only matching cards — whole-token FTS plus a small edit-distance tolerance (`hundread` matches `hundred`), and semantic ranking when embeddings exist.
- `search-empty` shows no cards and a `Clear search` button for a nonsense query.
- `search-clear` restores the card set.
- `search-save` Save as Space creates a Smart Space holding the query.
- `search-color` a query naming colors also ranks and surfaces images by their measured pixels (`item_colors`), even with no shared words — instant in preview; in the full app it needs the `image_palette` backfill to have run, so a freshly launched seeded library may not match yet.

## How to get to it (user POV)

- Click the search pill, or press Ctrl+K. The pill shows the current view's name at rest (`Everything`); its accessible name is `Search your mind`. While the field is focused it shows an `esc to close` hint.

## Driving it with agent-desktop

Preconditions: seeded library, Everything selected.

- **Focus by key.** `$I ad press ctrl+k --window-id '{window}'`; `$I tree | grep 'Search your mind'` shows `states=focused`.
- **Match.** `$I ad set-value "$($I ref textfield 'Search your mind')" hundred`; results debounce about 220 ms but wait ~3 s before asserting (semantic ranking can still be resolving; the query-side embedding waits at most ~5 s — a longer cold model load forfeits semantic for that query rather than extending the wait. On the seeded library there are no embeddings, so text alone answers), then `$I tree | grep -E '(article|group) "(Article|Note|Image|Post|Quote|Video|PDF|File|Book):'` shows only `Article: The Hundred-Year Language` (assert the card-kind prefix: the tree also carries landmark groups like `Window controls`; on Linux the card role is `article`, on Windows it may read `group`). `$I shot s1`.
- **Color.** `set-value` `blue`; `tree` then shows `Image:` cards whose text never says "blue" — seeded images rank by `item_colors` coverage. The palette data comes from the `image_palette` job, backfilled for seed images after launch (pure pixel work, no model): wait on `$I db "SELECT COUNT(*) n FROM jobs WHERE kind='image_palette' AND status IN ('pending','processing')"` → 0, not a fixed delay. The top cards are the highest-coverage blues; `$I shot`.
- **Empty.** `set-value` `zzzzqqqq`; no card groups remain and a button `Clear search` appears. `$I shot s2`.
- **Clear.** `$I ad click "$($I ref button 'Clear search')"`; card groups return (the rendered window of the virtualized grid, offscreen groups included; do not assert a number).
- **Save as Space.** Search `hundred` again, then blur the field with `$I ad press tab --window-id '{window}'`. A button `Save as Space` appears (it only shows once the field is unfocused). Click it, `set-value` the textfield `Space name` to `Hundred Smart`, click `Create Space`.
- **Proof.** `$I db "SELECT name,kind,query FROM spaces WHERE name='Hundred Smart'"` → kind `smart`, query `{"text":"hundred"}`; the sidebar link reads `Hundred Smart 1` and the Space shows the one article. Search alone stores nothing: `db "SELECT COUNT(*) n FROM items"` is unchanged around the query steps.

## Gotchas

- `set-value` on the search field does drive the app's search. Tab blurs the field; Escape blurs it too but clears the query first.
- Once the field blurs with a non-matching query, two controls named `Clear search` exist — the empty-state action and the filter row's chip — so `ref button 'Clear search'` reports 2 matches; resolve one from `tree` or re-focus the field first. `Save as Space` opens the same inline draft form the sidebar's `Add a Space` uses, not a dialog — flipping its kind radio to `Regular` drops the stored query silently, so read `kind`/`query` from `db` to prove a Smart Space resulted.
- Results update after a ~220 ms debounce; give it ~3 s. Enter submits at once, skipping the debounce. Clicking any sidebar row — Everything, Archive, or a Space — runs `search.clear()` on the row's click, so a query never survives a scope switch by click: a Space click shows the Space, not library-wide results. The filter row's `<n> results` only appears on the Everything scope while a query is active. A failed search renders `role="alert"` `Couldn’t search: <msg>` (curly `’`). When embeddings exist the semantic pass resolves behind the FTS results and is capped at ~5 s for the query vector — a longer model load just skips semantic for that query.
- Full-app search is whole-token text (FTS) plus a bounded typo tolerance (`hundread` matches `hundred`; a bare prefix like `hund` still does not) plus optional semantic ranking: a semantic match may add unrelated cards once embeddings exist. Search never downloads the model (`embedQuery` may not use the network): without it the semantic pass quietly contributes nothing (`embedQuery` fails fast on missing model assets) and text ranking alone answers. In the web preview the matcher is plain substring (`matchesSearch`), so `hund` DOES match there — never port a full-app no-match assertion to a preview drive.
- A query of only color words (the 12 families, aliases like `navy`/`crimson`, shade prefixes like `light`/`deep`) surfaces unarchived images whose `item_colors` coverage is ≥5%, cards sharing no words with the query. In a mixed query the color words (and fillers like `and`/`the`) drop out of the FTS text and rerank by the asked-for families instead, so `red car` text-searches `car` and orders red first; the full query is still what gets embedded.
- Typing in the field while a Space or the Archive is selected navigates to Everything — search is always library-wide, there is no in-space filter. Escape in the focused field clears the query and blurs. Saving a Smart Space with Save as Space clears the search and lands you in the new Space.
- Smart Space evaluation does not apply the color path: a `blue` Smart Space stores `{"text":"blue"}` but lists only text/semantic matches, so pixel-matched images silently drop out of it.
- Focusing the field swaps the resting pill's view-name label for the mascot's eyes (an aria-hidden canvas: present in focused-field screenshots, never in `tree`/`ref`).
