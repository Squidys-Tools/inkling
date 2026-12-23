# Search

Search narrows the library to items matching a query, shows an empty state with Clear search when nothing matches, and can save the query as a Smart Space. Status: **driven** on 2026-11-19 (query narrows, empty state + Clear search, Save as Space persists `kind='smart'`); typo tolerance driven 2026-11-30 on Windows (`hundread` matched `The Hundred-Year Language`). The `/` shortcut focuses the same field: `$I command press key=/`.

## Sub-features

- `search-focus` Ctrl+K focuses the search field.
- `search-match` shows only matching cards — whole-token FTS with the last word also matched as a prefix (`hund` matches `hundred`), a small edit-distance tolerance (`hundread` matches `hundred`), and semantic matches appended after the text matches when embeddings exist.
- `search-empty` shows no cards, the headline `No matches for “<query>”` (the empty library says `Nothing surfaced yet.` instead) and a `Clear search` button for a nonsense query.
- `search-clear` restores the card set.
- `search-save` Save as Space creates a Smart Space holding the query.
- `search-color` a query naming colors also ranks and surfaces images by their measured pixels (`item_colors`), even with no shared words — instant in preview; in the full app it needs the `image_palette` backfill to have run, so a freshly launched seeded library may not match yet.

## How to get to it (user POV)

- Click the search pill, or press Ctrl+K. The pill shows the current view's name at rest (`Everything`); its accessible name is `Search your library`. While the field is focused it shows an `esc to close` hint.
- A leading `>` switches the same field to commands and destinations instead of library search; see [command-mode](./command-mode.md).

## Driving it through the app

Preconditions: seeded library, on `/`.

- **Focus.** `$I command search` (Ctrl+K); `state.focus` is `{textbox, Search your library}`. The query outlives a blur and a page change, and `type` appends to it: start from an empty field (`press key=Escape` while it is focused clears it).
- **Match.** `$I command type text=hundred`. Results debounce about 220 ms; read `state` until `cards` settles (the query-side embedding waits at most ~5 s; text answers even when no embedding exists). `state.cards` must include `preview-article`, `The Hundred-Year Language`; assert the exact one-card array only before any item in the run has embeddings. In a combined maintenance run the earlier capture/edit passes create embeddings, so semantic ranking may add other cards. `$I snap s1`.
- **Color.** Clear the field (`press key=Escape`, then `command search`, then read `state` until focus is `{textbox, Search your library}`: the two travel separate pipes) and type `blue`; `state.cards` lists seeded images whose text never says "blue", ranked by `item_colors` coverage. The palette comes from the `image_palette` job, backfilled for seed images after launch (pure pixel work, no model): wait on `$I db "SELECT COUNT(*) n FROM jobs WHERE kind='image_palette' AND status IN ('pending','processing')"` → 0, not a fixed delay. `$I snap <name>`.
- **Empty.** Clear and refocus again (`press key=Escape`, `command search`, read `state` until focus is the field), then `type text=zzzzqqqq`; `state.cards` is empty and `$I snap s2` shows `Clear search`.
- **Clear.** `$I command press key=Escape` clears the query and blurs the field; `state.cards` returns to the rendered window of the virtualized grid (do not assert a number). So does the filter row's `Clear search` chip: `click control=clear-search` (the empty state's own `Clear search` button is `empty-state-action`; it also puts focus back in the search field).
- **Save as Space.** `$I command search`, read `state` until focus is the field, `type text=hundred`, then `$I command press key=Tab` to blur the field: `Save as Space` appears only once the field is unfocused. `$I command click control=save-as-space`; the inline form focuses an empty `Space name`: read `state` until focus is `{textbox, Space name}`, then `$I command type 'text=Hundred Smart'`, `$I command press key=Enter`.
- **Proof.** `$I db "SELECT name,kind,query FROM spaces WHERE name='Hundred Smart'"` → kind `smart`, query `{"text":"hundred"}`; the Space shows the one article. Search alone stores nothing: `db "SELECT COUNT(*) n FROM items"` is unchanged around the query steps. Driven through the app on the Linux box on 2026-12-05.

## Gotchas

- `set-value` on the search field does drive the app's search. Tab blurs the field; Escape blurs it too but clears the query first.
- Once the field blurs with a non-matching query, two controls named `Clear search` exist — the empty-state action and the filter row's chip — so `ref button 'Clear search'` reports 2 matches; resolve one from `tree` or re-focus the field first. `Save as Space` opens the same inline draft form the sidebar's `Add a Space` uses, not a dialog, set to Smart with the query in its `space-draft-search` field. Switching `space-kind` to `regular` hides the field and the hint says the search will not be saved; switching back restores it. Read `kind`/`query` from `db` to prove a Smart Space resulted.
- Results update after a ~220 ms debounce; give it ~3 s. Enter submits at once, skipping the debounce. Clicking any sidebar row — Everything, Trash, or a Space — runs `search.clear()` on the row's click, so a query never survives a scope switch by click: a Space click shows the Space, not library-wide results. The filter row's `<n> results` only appears on the Everything scope while a query is active, and not when nothing matched. A failed search renders `role="alert"` `Search didn’t finish.` (curly `’`) with a `Try again` button (`click control=retry-search`); the raw reason goes to the renderer console only. When embeddings exist the semantic pass resolves behind the FTS results, adds its matches after them without moving any, and is capped at ~5 s for the query vector — a longer model load just skips semantic for that query.
- Full-app search is whole-token text (FTS) with the last word of two or more letters also a prefix (`hund` matches `hundred`; `hund year` does not, since only the last word is a prefix), plus a bounded typo tolerance (`hundread` matches `hundred`) plus optional semantic matches: a semantic match may add unrelated cards once embeddings exist. Search never downloads the model (`embedQuery` may not use the network): without it the semantic pass quietly contributes nothing (`embedQuery` fails fast on missing model assets) and text ranking alone answers. In the web preview the matcher is plain substring (`matchesSearch`), so `ndred` matches there and not in the full app — never port a full-app no-match assertion to a preview drive.
- A query of only color words (the 12 families, aliases like `navy`/`crimson`, shade prefixes like `light`/`deep`) surfaces unarchived images whose `item_colors` coverage is ≥5%, cards sharing no words with the query. In a mixed query the color words (and fillers like `and`/`the`) drop out of the FTS text and rerank by the asked-for families instead, so `red car` text-searches `car` and orders red first; the full query is still what gets embedded.
- Typing in the field while a Space or the Trash is selected navigates to Everything — search is always library-wide, there is no in-space filter. Escape in the focused field clears the query and blurs. Saving a Smart Space with Save as Space clears the search and lands you in the new Space.
- Smart Space evaluation does not apply the color path: a `blue` Smart Space stores `{"text":"blue"}` but lists only text/semantic matches, so pixel-matched images silently drop out of it.
- Focusing the field swaps the resting pill's view-name label for the mascot's eyes (an aria-hidden canvas: present in focused-field screenshots, never in `tree`/`ref`).
