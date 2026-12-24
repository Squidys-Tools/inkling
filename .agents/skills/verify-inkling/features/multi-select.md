# Multi-select and bulk actions

Cards can be picked together and acted on from a floating selection bar. Ctrl/Cmd-click toggles one card, Shift-click or Shift+Arrow picks a range, the corner circle `select-<itemId>` toggles one card without opening it, **Ctrl+A** picks every card in the view, and **Escape** or `selection-clear` clears the picking. The bar shows `<n> selected` and offers Add to Space, Remove from Space inside a regular Space, Move to Trash or Restore, Copy links, and Clear selection. Bulk archive/restore and Space filing each make one toast with one Undo that reverses exactly what changed. Status: **driven** on 2026-12-21 on Windows 11 (select all/clear, individual picks, bulk copy toast and clipboard text, filing and removal with database proofs, bulk archive, timed Undo, and restore), and redriven with the Trash labels on 2026-12-23 on Windows 11 (Move to Trash bar label, `Moved <n> items to the Trash` toast, timed bulk Undo, Trash-view restore). Redriven end to end on 2026-12-24 on the Linux instabox: select all/clear, individual picks, Copy links, Space filing/removal, bulk Trash, timed Undo and Trash-view restore.

## Sub-features

- `selection-toggle` the card's corner circle or Ctrl/Cmd-click toggles one card; Shift-click and Shift+Arrow replace or extend a range from the anchor.
- `selection-all` `selectAll` picks the whole view, including cards not yet drawn, and `clearSelection` or Escape clears it.
- `selection-space` Add to Space files every picked card in one regular Space; Remove from Space appears inside that Space and takes them out. Already-correct memberships are skipped and reported as `Already in <name>` or `Not in <name>`.
- `selection-archive` Move to Trash moves the picked active cards to the Trash; in the Trash view the bar instead offers Restore.
- `selection-copy` Copy links writes the picked items' web links one per line, in grid order, and the button label counts them when only some cards have links.
- `selection-undo` one toast Undo reverses the rows the bulk action actually moved, never rows that were already in the target state.

## How to get to it (user POV)

- Click a card's corner circle, or Ctrl/Cmd-click cards. Shift-click another card for a range. Use the floating bar at the bottom; press **Esc** or its **×** to clear the picking.

## Driving it through the app

Preconditions: seeded library. Selection belongs to the current view: a card that leaves the view leaves the selection, and a new scope or search starts with none.

- **Select all and clear.** `$I command selectAll` shows the bar with `selection-add-to-space`, `selection-archive`, `selection-copy-links` and `selection-clear`; in the seeded Everything view the copy button reads `Copy 42 links` because only 42 active items have links. `$I snap <name>`. `$I command clearSelection` removes the bar.
- **Pick cards individually.** `$I command click control=select-<itemId>` once per card. Two picked cards show `2 selected`; the circle's accessible label changes to `Deselect <title>`. `$I snap <name>`.
- **File in a Space.** `$I command click control=selection-add-to-space` opens the Space menu; read `state.menu`, then `$I command choose id=add:<spaceId>`. The toast reads `Added 2 items to <name>`. Prove the write with `$I db "SELECT item_id FROM space_items WHERE space_id='<spaceId>' AND item_id IN ('<first>','<second>') ORDER BY item_id"`. The toast's Undo is `toast-space-many:<spaceId>`.
- **Remove in that Space.** Navigate to `/space/<spaceId>`, pick the same cards, and `$I command click control=selection-remove-from-space`. The toast reads `Removed 2 items from <name>` and the membership query returns no rows.
- **Copy links.** `$I command click control=selection-copy-links` toasts `2 links copied` for two link cards. Read the text clipboard with `$I ad clipboard-get` when clipboard content matters; the toast alone proves only the completed handler.
- **Bulk move to Trash.** Pick two active cards, click `selection-archive` (bar label `Move to Trash`), and prove `archived = 1` in `items`. The toast is `Moved 2 items to the Trash` with Undo control `toast-archive-many:<firstMovedId>`.
- **Undo immediately.** Start `$I click-await control-prefix=toast-archive-many:` right after the bulk click. It polls `state` inside one process and clicks the one enabled matching control as soon as the toast exists, refusing ambiguity; with an exact id use `$I click-await control=toast-archive-many:<firstMovedId>`. Then prove `archived = 0` for both rows. Take screenshots and long state reads after that click, not before it: on Windows one `$I state` or `snap` process can take seconds, and a shell chain can outlast the toast's roughly 8 s lifetime. `command click` answers 202 even when the control is already gone, so the database rows are the proof.
- **Bulk restore.** In `/trash`, pick trashed cards; the bar swaps Move to Trash for `selection-restore`. Clicking it toasts `Restored 2 items` and the rows read `archived = 0`.

## Gotchas

- Unknown ids and cards already in the target state are skipped by the backend. The toast counts only what moved, and its Undo moves back only those rows.
- A Smart Space is search results, not a membership: archiving a card can make it leave the Smart Space even though no `space_items` row changed. Use a regular Space for membership proofs.
- `Copy links` is disabled when none of the picked cards has a web link. Its label is singular/plural and, for a mixed picking, `Copy <n> link(s)`.
- The selection bar floats over the grid but does not modal-scope commands. `state.controls` still lists grid card controls behind it.
