# Spaces

Spaces are named collections in the sidebar: Smart (a saved search) or Regular (hand-filed). Status: **driven** on Linux and Windows. Not driven: dragging a row to reorder it (needs `--headed`), and a Smart Space's remembered count after a restart (`launch` reseeds). A card's or a row's right-click menu opens through `$I command openMenu`.

## Sub-features

- `space-create-regular` creates a Regular Space, the form's default from `+`.
- `space-create-smart` creates a Smart Space from the form (switched to Smart, with a search).
- `space-search-edit` edits a Smart Space's search in the one-line header above its grid.
- `space-rename` renames a Space.
- `space-file` files an item into a Regular Space through the card menu's `Add to Space` submenu or the item view's `Add to Space` menu.
- `space-delete` deletes a Space (populated Regular Spaces ask in an in-app dialog) and keeps the items.
- `space-color` picks a row's color from the row menu's row of six swatches.
- `space-move` reorders rows through the row menu's `Move up`/`Move down`.
- `space-shuffle` the row menu's first item, `Shuffle this Space`, opens a shuffle of just that Space — see [shuffle](./shuffle.md).

## How to get to it (user POV)

- Sidebar **Add a Space** (the `+` beside the Spaces heading); each row is a `<name>` link (count as a separate statictext) with a menubutton `Actions for <name>` — visually hidden until the row is hovered or focused, but always in the tree — whose menu opens with `Shuffle this Space` (see [shuffle](./shuffle.md)), then `Rename`, a row of six color swatches (the current one checked), `Move up`, `Move down`, `Delete Space`. The compact rail has no `Actions for` button; there the row link's context menu (Shift+F10 or the `ContextMenu` key, or right-click where driveable) carries it. Shift+F10 or `ContextMenu` on a full row's link opens the same menu, and double-clicking the link renames in place. The cover is decorative and has no accessible name: a Regular Space's newest picture in a dashed outline, a Smart Space's two latest matches split by a diagonal seam, both in the Space's color. Settings > Appearance > **Space pictures** switches the segmented `appearance-sidebar` between `One` (value `cover`, the default) and `Four` (value `strip` — name over four pictures; a Smart strip's four panes are cut by slanted seams, dashed past its last known match).
- Search > Save as Space (see search.md).
- Item view > **Add to Space**, a flat menu of the Spaces. The card's right-click menu nests the same actions in an `Add to Space` submenu (`presentation.ts`), which also lists `Add to <smart>` for each Smart Space the item is excluded from, while `Remove from <current>` stays top-level when opened inside a Space.
- A Smart Space's view: the one-line header under the search bar shows its search (`edit-space-search`); clicking it swaps in the field `space-search`.

## Driving it through the app

Preconditions: seeded library. Nine Spaces exist — six Regular (`Design references`, `Read later`, `Weekend reading`, `Japan, spring 2027 🌸`, `Things to read when the internet is down and the kettle is on`, `Gift ideas`) and three Smart (`Kyoto`, `All my notes`, `Mountains`). Read a Space's id with `$I db "SELECT id,name FROM spaces"`. Every step below is a `$I command`; check each with `$I state` and the `db` row. Driven on the Linux box on 2026-12-04.

- **Regular.** `command newSpace`, then read `state` until focus is `{textbox, Space name}` and the `space-kind` control's value is `regular`. `command type 'text=Verify Regular'`, then `command press key=Enter` → route `/space/<new id>`, toasts include `Space created`. `db "SELECT name,kind,query FROM spaces WHERE name='Verify Regular'"` → kind `regular`, query `{}`.
- **Smart.** `command newSpace`, read `state` until focus is `{textbox, Space name}`, `type 'text=Verify Smart'`, `command select control=space-kind value=smart` → the `space-draft-search` field appears. `click control=space-draft-search`, `type text=kyoto`, `press key=Enter`. `db` → kind `smart`, query `{"text":"kyoto"}`. With the search left empty, query is `{}` (an empty Smart Space matches every active item; caveat: an empty query plus a name that is only photo subjects, like `Cats`, matches only those subjects). Always read `kind` from `db`.
- **Edit a Smart Space's search.** `navigate to=/space/<smart id>`, `click control=edit-space-search` → focus `{textbox, Search for <name>}` with the search selected. `type text=rail`, `press key=Enter` → `db "SELECT query FROM spaces WHERE id='<id>'"` → `{"text":"rail"}` (an item kind stored in the query stays), and the grid and its `<n> matches` follow. `press key=Escape` instead leaves the query untouched; an emptied field with Enter also leaves it untouched.
- **Row menu.** `command openMenu space=<id>` → `state.menu` is `Actions for <name>` with ids `shuffle` first, then `rename`, `color:blue`, `color:orange`, `color:green`, `color:pink`, `color:purple`, `color:yellow` (the current color has `checked: true`, the others `checked: false`), `up`, `down`, `delete` (`up` is disabled on the first row, `down` on the last, as `enabled: false`). `command choose id=color:green` sets the color (`db "SELECT color FROM spaces WHERE id='<id>'"`); `choose id=up`/`down` reorders (`db "SELECT name, position FROM spaces ORDER BY position"`).
- **Rename.** `openMenu space=<id>`, `choose id=rename` → focus `{textbox, Rename Verify Regular}` with the name selected. `type 'text=Verify Renamed'`, `press key=Enter` → toasts include `Space renamed`, `db` name `Verify Renamed`.
- **File an item.** `command navigate to=/`, then `command openMenu item=12` (`Note: Books to reread this fall`; the card must be in `state.cards`) → `state.menu` `Item actions` lists `space:<id>` entries for every Regular Space (`Add to …`, or `Remove from …` for a member), never a Smart one. On screen these sit inside the `Add to Space` submenu; `state.menu` lists them flat, and `choose` picks one without opening it. `choose id=space:<id>` → `db "SELECT item_id FROM space_items WHERE space_id='<id>'"` → `12`; `$I snap <name>` shows the sidebar count `1`.
- **Delete populated.** `openMenu space=<id>`, `choose id=delete` → `state.confirm` `{message: "Delete the Space “Verify Renamed”?", detail: "Its 1 item stays in your library.", confirmLabel: "Delete Space"}`, focus `{button, Cancel}`. `command answer confirm=false` keeps it; repeat and `answer confirm=true` → toasts include `Space deleted`, no `spaces` row, item `12` still in `items`. The toast carries Undo as `toast-space-deleted:<id>` for about 8 s; start `$I click-await control=toast-space-deleted:<id>` immediately after deleting to restore the `spaces` row and its surviving `space_items`/`space_exclusions` rows inside that lifetime (the action was proven on Windows on 2026-12-12). Undo is memory-only; once the toast closes there is no other in-app undo.
- **Card-menu remove and allow-in.** Inside a Space (`navigate to=/space/<id>`), `openMenu item=<id>` lists a top-level `remove-here` (`Remove from <current>`). In a Smart Space it writes a `space_exclusions` row; in a Regular Space it deletes the `space_items` row instead — assert the right table; toasts `Removed from <name>`. In Everything the same card's menu then lists `allow:<smart id>` (`Add to <smart>`), which deletes the exclusion and toasts `Added to <name>`. The sidebar count is remembered, not live: it catches up when the Space is next opened.
- **Compact rail.** `command toggleSidebar` collapses the sidebar after a 300 ms glide that `state` does not show: `$I snap <name>` until the rail of covers shows, or `openMenu` can still hit the full row (same `data-space-id`, same menu). Then `openMenu space=<id>` → `state.menu` `Actions for <name>` with the same ids. Close it (`press key=Escape`, or `choose`) before `toggleSidebar` restores the sidebar. Driven through the app on the Linux box on 2026-12-05 (`seed-read-later`).
- **Evidence.** `$I snap <name>` after create, after filing (sidebar count) and with the confirm open; plus the `db` rows above.

- **From the item view.** `navigate to=/item/12`, `click control=keep-in-space` (the `Add to Space` button) → `state.menu` lists one item per Regular Space by its bare id (`seed-design-references`, `Add to Design references`), not `space:<id>`. `choose id=<space id>` → toasts include `Added to <name>`, and `space_items` gains the row. Driven on the Linux box on 2026-12-05.

Not driven through the API: dragging a row to reorder (needs `--headed`) and double-click rename.

## Gotchas

- An empty `Space name` keeps `Create Space` disabled, so `press key=Enter` does nothing.
- `openMenu`, `navigate` and `newSpace` are declined while a dialog is open; `choose` and `answer` are what settle a menu or confirm. `openMenu item=<id>` does nothing for a card outside `state.cards` (scrolled away, or under the item view).
- Only a populated Regular Space asks before delete; an empty Regular Space and every Smart Space delete at once, so `state.confirm` stays null. Rename commits on blur as well as Return.
- With agent-desktop: the kind radios' inputs are visually hidden, so `click`/`set-value` on them time out on Windows (use `select control=space-kind`), and while the delete `alertdialog` is open the Windows accessibility channel wedges (`ref`/`tree` time out until it closes). The API route above has neither problem.
