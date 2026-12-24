# Trash and restore

Move to Trash takes an item out of Everything into the Trash view at once, with Undo in its toast; Restore brings it back. For picking several cards and using the bulk bar, see [multi-select](./multi-select.md). The Trash was called the Archive until 2026-12-18; the database column (`archived`), the RPCs (`setArchived`, `deleteArchived`) and the control and menu ids (`archive`, `restore`, `delete`, `delete-archive`) kept their names, and `/archive` redirects to `/trash`. Status: **driven** as the Archive on 2026-11-19 (from the item view, the view's card controls incl. the `Archived <when>` line, Restore from the item view, both toasts) and on 2026-12-05 through the app on the Linux box (archive, restore and permanent delete from the card menu, with its confirm). The Trash strings, `/trash` route and Undo were redriven in the desktop app on 2026-12-23 on Windows 11 (card-menu move to Trash, the Trash view, restore, item-view re-trash with timed toast Undo, permanent-delete cancel and confirm). `Empty Trash…` is deliberately not driven. Redriven end to end on 2026-12-24 on the Linux instabox: card-menu Trash, the Trash view, Restore, permanent-delete cancel and confirm, and item-view Trash with a prearmed timed Undo.

## Sub-features

- `trash-item` moves an item to the Trash from the card menu, the item view, or the `moveToTrash` command (Delete or Backspace on a focused card or an open item; ⌘⌫ or ⌫ on macOS; never in a text field). No confirm: the toast's `Undo` is the way back.
- `trash-view` lists items in the Trash as faded cards with a bar along the bottom on hover holding a `Trashed <when>` line, `Restore` and `Delete <title>`, plus an `Empty Trash…` header action. Nothing is deleted on its own.
- `trash-restore` restores an item to Everything — from a card's right-click menu as driven here, from the card's `Restore` or the item view, and silently by recapturing a trashed URL, image, note or quote (dedupe flips `archived` back to 0; see [capture-link](./capture-link.md), [capture-note](./capture-note.md) and [capture-quote](./capture-quote.md)).

## How to get to it (user POV)

- Open an item (a note card lands on its item view like any card), choose **Move to Trash**, or press Delete; open the sidebar link **Trash**; choose **Restore** on a card.

## Driving it through the app

Preconditions: seeded library. Before the first step the Trash holds 8 seeded cards (`8 items` in the header; `9 items` after it): 3 trashed copies of active items (`archive-5`, `archive-10`, `archive-12`, same titles as the active items) plus 5 Trash-only seeds (`seed-shot-chart`, `seed-note-arabic`, `seed-quote-goethe`, `seed-pdf-lease-ja`, `seed-file-tripod-stl`). Everything counts the 99 active rows; the seed writes 107 `items` in total.

- **Move to Trash.** `$I command openMenu item=12`; `state` shows `menu` `Item actions` with `open`, a `space:<id>` entry per Regular Space, and `archive` (`Move to Trash`). `$I command choose id=archive` → toasts include `Moved to Trash`, and `12` leaves `state.cards`. `$I db "SELECT id,archived FROM items WHERE id IN ('12','archive-12')"` → both `1`.
- **View.** `$I command navigate to=/trash` (or `/archive`, which redirects); `state.cards` lists the trashed ids. `$I snap <name>` shows the header `Trash`, `<n> item(s), kept until you restore or delete them`, `Empty Trash…`, and each card dimmed with its `Trashed <when>` line (`Trashed just now`, `Trashed today` for 1–24 h, `Trashed Nov 18`; it reads `updated_at`, so a later edit relabels it). An empty Trash renders `EmptyState` `Trash is empty.` instead, with no header and no `Empty Trash…`.
- **Restore.** `$I command openMenu item=archive-5` → menu `restore` (`Restore to library`) and `delete` (`Delete permanently`). `$I command choose id=restore` → toasts include `Restored to library`, `archive-5` leaves `state.cards`, and `db` reads `archived` `0`.
- **Delete for good.** `openMenu item=seed-note-arabic`, `choose id=delete`; `state.confirm` reads `Delete “<title>” for good?` with detail `It leaves every Space, and its files are removed from the library.` and `confirmLabel` `Delete`. `$I command answer confirm=false` cancels and the row stays; reopen it (`openMenu`, `choose id=delete`) and `answer confirm=true` deletes, toasts `Deleted permanently`, and the row is gone from `db`. Irreversible: drive it on a seed row only.
- **From the item view.** `$I command navigate to=/item/<id>`; `state.controls` lists `archive` (the `Move to Trash` button), or `restore` and `delete` on a trashed item. `$I command click control=archive` → the view closes, toasts include `Moved to Trash`, and `state.controls` gains the toast's `toast-archive:<id>` (its `Undo`) and `dismiss-archive:<id>`. `click control=toast-archive:<id>` before the toast times out (about 8 s) undoes it: `db` reads `archived` `0`. Driven as the Archive on the Linux box on 2026-12-05 (item `12`; Undo on item `10`).
- **By key.** On an open item, `$I command moveToTrash` does what the `Move to Trash` button does. In the grid it acts on the focused card and does nothing when no card has focus or the focused card is already in the Trash.

## Gotchas

- Twin titles (the seed's `archive-*` copies, an item you trashed) are why the recipe works by id: `openMenu` and `db` take ids, so twins never collide.
- `Empty Trash…` asks `Delete all <n> items in the Trash for good?` (`Delete the item in the Trash for good?` for one) with `confirmLabel` `Empty Trash`, not `Delete`, and toasts `Deleted <n> items permanently` (`Deleted 1 item permanently` for one). It is irreversible and not part of this journey.
- Toasts stack: `Moved to Trash` and `Restored to library` can both be on screen, so read `toasts` as "includes". Each toast's `Undo` is its own `toast-<toast id>` control: read the id from `state.controls`.
