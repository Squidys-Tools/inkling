# Search

Search narrows the library to items matching a query, with `type:`/`site:`/`date:` filters, browse chips and a Space scope, shows an empty state with Clear search when nothing matches, and can save the query as a Smart Space. Status: **driven** on 2026-11-19 (query narrows, empty state + Clear search, Save as Space persists `kind='smart'`); typo tolerance driven 2026-11-30 on Windows (`hundread` matched `The Hundred-Year Language`). The `/` shortcut focuses the same field: `$I command press key=/`.

## Sub-features

- `search-focus` Ctrl+K focuses the search field.
- `search-match` shows only matching cards — whole-token FTS plus a small edit-distance tolerance (`hundread` matches `hundred`), and semantic ranking when embeddings exist.
- `search-empty` shows no cards and a `Clear search` button for a nonsense query.
- `search-clear` restores the card set.
- `search-save` Save as Space creates a Smart Space holding the query.
- `search-browse` the focused, empty field shows browse chips (one per kind the library holds, plus Today, This week, This month); a chip writes its token and the grid narrows at once.
- `search-tokens` `type:`, `site:` and `date:` tokens filter text and semantic matches alike; a token that does not parse stays a word.
- `search-scope` in a Space, search runs inside it behind an `in <Space>` chip; Backspace on the empty field or the chip's × widens to Everything.
- `search-color` a query naming colors also ranks and surfaces images by their measured pixels (`item_colors`), even with no shared words — instant in preview; in the full app it needs the `image_palette` backfill to have run, so a freshly launched seeded library may not match yet.

## How to get to it (user POV)

- Click the search pill, or press Ctrl+K. The pill shows the current view's name at rest (`Everything`); its accessible name is `Search your mind`. While the field is focused it shows an `esc to close` hint.

## Driving it through the app

Preconditions: seeded library, on `/`.

- **Focus.** `$I command search` (Ctrl+K); `state.focus` is `{textbox, Search your mind}`. The query outlives a blur and a page change, and `type` appends to it: start from an empty field (`press key=Escape` while it is focused clears it).
- **Match.** `$I command type text=hundred`. Results debounce about 220 ms; read `state` until `cards` settles (the query-side embedding waits at most ~5 s; text answers even when no embedding exists). `state.cards` must include `preview-article`, `The Hundred-Year Language`; assert the exact one-card array only before any item in the run has embeddings. In a combined maintenance run the earlier capture/edit passes create embeddings, so semantic ranking may add other cards. `$I snap s1`.
- **Color.** Clear the field (`press key=Escape`, then `command search`, then read `state` until focus is `{textbox, Search your mind}`: the two travel separate pipes) and type `blue`; `state.cards` lists seeded images whose text never says "blue", ranked by `item_colors` coverage. The palette comes from the `image_palette` job, backfilled for seed images after launch (pure pixel work, no model): wait on `$I db "SELECT COUNT(*) n FROM jobs WHERE kind='image_palette' AND status IN ('pending','processing')"` → 0, not a fixed delay. `$I snap <name>`.
- **Browse.** Clear and refocus (`press key=Escape`, `command search`, read `state` until focus is the field). `click control=browse-note`: the field holds `type:note `, `state.cards` are notes only (no typing, no pause), and the chip reads pressed. `click control=browse-note` again empties the field. Kind chips are `browse-<kind>` (`browse-image`, `browse-screenshot`, `browse-article`, `browse-quote`, `browse-pdf`, `browse-video`, `browse-post`, `browse-book`, `browse-file`), shown only for kinds the library holds; dates are `browse-today`, `browse-this-week`, `browse-this-month`. `$I snap <name>`.
- **Tokens.** Clear and refocus, then `type 'text=type:image kyoto'`: only images that match `kyoto`. `type:spreadsheet` stays a word and matches nothing. The RPC takes the same filters as fields: `search {query, limit, kind?, site?, date?, spaceId?}`; an unknown `kind`, `site` or `date` fails.
- **Scope.** Open a Regular Space (`navigate` to `/space/<id>`), `command search`, `type text=<word>`: the route stays on the Space, the field shows `in <Space name>`, and `state.cards` are only that Space's matches. `press key=Backspace` on the emptied field, or `click control=search-scope`, navigates to `/` and the same query searches everything.
- **Empty.** Clear and refocus again (`press key=Escape`, `command search`, read `state` until focus is the field), then `type text=zzzzqqqq`; `state.cards` is empty and `$I snap s2` shows `Clear search`.
- **Clear.** `$I command press key=Escape` clears the query and blurs the field; `state.cards` returns to the rendered window of the virtualized grid (do not assert a number). So does the filter row's `Clear search` chip: `click control=clear-search` (the empty state's own `Clear search` button is `empty-state-action`).
- **Save as Space.** `$I command search`, read `state` until focus is the field, `type text=hundred`, then `$I command press key=Tab` to blur the field: `Save as Space` appears only once the field is unfocused. `$I command click control=save-as-space`; the inline form focuses an empty `Space name`: read `state` until focus is `{textbox, Space name}`, then `$I command type 'text=Hundred Smart'`, `$I command press key=Enter`.
- **Proof.** `$I db "SELECT name,kind,query FROM spaces WHERE name='Hundred Smart'"` → kind `smart`, query `{"text":"hundred"}`; the Space shows the one article. Search alone stores nothing: `db "SELECT COUNT(*) n FROM items"` is unchanged around the query steps. Driven through the app on the Linux box on 2026-12-05.

## Gotchas

- `set-value` on the search field does drive the app's search. Tab blurs the field; Escape blurs it too but clears the query first.
- Once the field blurs with a non-matching query, two controls named `Clear search` exist — the empty-state action and the filter row's chip — so `ref button 'Clear search'` reports 2 matches; resolve one from `tree` or re-focus the field first. `Save as Space` opens the same inline draft form the sidebar's `Add a Space` uses, not a dialog — flipping its kind radio to `Regular` drops the stored query silently, so read `kind`/`query` from `db` to prove a Smart Space resulted.
- Results update after a ~220 ms debounce; give it ~3 s. Enter submits at once, skipping the debounce. Clicking Everything or a Space keeps the query and searches there; only the Archive row runs `search.clear()`. Save as Space is absent while the search is scoped to a Space. The filter row's `<n> results` only appears on the Everything scope while a query is active. A failed search renders `role="alert"` `Couldn’t search: <msg>` (curly `’`). When embeddings exist the semantic pass resolves behind the FTS results and is capped at ~5 s for the query vector — a longer model load just skips semantic for that query.
- Full-app search is whole-token text (FTS) plus a bounded typo tolerance (`hundread` matches `hundred`; a bare prefix like `hund` still does not) plus optional semantic ranking: a semantic match may add unrelated cards once embeddings exist. Search never downloads the model (`embedQuery` may not use the network): without it the semantic pass quietly contributes nothing (`embedQuery` fails fast on missing model assets) and text ranking alone answers. In the web preview the matcher is plain substring (`matchesSearch`), so `hund` DOES match there — never port a full-app no-match assertion to a preview drive.
- A query of only color words (the 12 families, aliases like `navy`/`crimson`, shade prefixes like `light`/`deep`) surfaces unarchived images whose `item_colors` coverage is ≥5%, cards sharing no words with the query. In a mixed query the color words (and fillers like `and`/`the`) drop out of the FTS text and rerank by the asked-for families instead, so `red car` text-searches `car` and orders red first; the full query is still what gets embedded.
- Typing in the field while a Space is selected searches inside it (`search {spaceId}`); in the Archive or on an item page it navigates to Everything. A Smart Space scope is the Space's capped matches (at most 200); a Regular Space scope is all its unarchived members. Escape in the focused field, or on a browse chip, clears the query and blurs.
- The browse chips show only while the focused field holds no words (tokens alone keep them). Focus moving from the field to a chip keeps search open. Saving a Smart Space with Save as Space clears the search and lands you in the new Space.
- Smart Space evaluation does not apply the color path: a `blue` Smart Space stores `{"text":"blue"}` but lists only text/semantic matches, so pixel-matched images silently drop out of it.
- Focusing the field swaps the resting pill's view-name label for the mascot's eyes (an aria-hidden canvas: present in focused-field screenshots, never in `tree`/`ref`).
