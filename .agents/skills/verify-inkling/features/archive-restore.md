# Archive and restore

Archiving moves an item out of Everything into the Archive view; Restore brings it back. For picking several cards and using the bulk bar, see [multi-select](./multi-select.md). Status: **driven** on 2026-11-19 (Archive from the item view, the view's card controls incl. the `Archived <when>` line, Restore from the item view, both toasts). On 2026-12-05 driven through the app on the Linux box: archive, restore and permanent delete from the card menu, with its confirm. `Delete all…` is deliberately not driven.

## Sub-features

- `archive-item` archives from the item view.
- `archive-view` lists archived items as ordinary cards with an `Archived <when>` line and `Restore`/`Delete <title>` on hover, plus a `Delete all…` header action.
- `archive-restore` restores an item to Everything — from a card's right-click menu as driven here, from the card's `Restore` or the item view, and silently by recapturing an archived URL, image, note or quote (dedupe flips `archived` back to 0; see [capture-link](./capture-link.md), [capture-note](./capture-note.md) and [capture-quote](./capture-quote.md)).

## How to get to it (user POV)

- Open an item (a note card lands on its item view like any card), choose **Archive**; open the sidebar link **Archive**; choose **Restore** on a card.

## Driving it through the app

Preconditions: seeded library. Before the Archive step the Archive view holds 8 seeded cards (`8 items` in the header; `9 items` after it): 3 archived copies of active items (`archive-5`, `archive-10`, `archive-12`, same titles as the active items) plus 5 archive-only seeds (`seed-shot-chart`, `seed-note-arabic`, `seed-quote-goethe`, `seed-pdf-lease-ja`, `seed-file-tripod-stl`). Everything counts the 99 active rows; the seed writes 107 `items` in total.

- **Archive.** `$I command openMenu item=12`; `state` shows `menu` `Item actions` with `open`, a `space:<id>` entry per Regular Space, and `archive`. `$I command choose id=archive` → toasts include `Archived`, and `12` leaves `state.cards`. `$I db "SELECT id,archived FROM items WHERE id IN ('12','archive-12')"` → both `1`.
- **View.** `$I command navigate to=/archive`; `state.cards` lists the archived ids. `$I snap <name>` shows the header `Archive`, `<n> item(s), kept until you restore or delete them`, `Delete all…`, and each card dimmed with its `Archived <when>` line (`Archived just now`, `Archived today` for 1–24 h, `Archived Nov 18`; it reads `updated_at`, so a later edit relabels it). An empty Archive renders `EmptyState` instead, with no header and no `Delete all…`.
- **Restore.** `$I command openMenu item=archive-5` → menu `restore` (`Restore to library`) and `delete` (`Delete permanently`). `$I command choose id=restore` → toasts include `Restored to library`, `archive-5` leaves `state.cards`, and `db` reads `archived` `0`.
- **Delete for good.** `openMenu item=seed-note-arabic`, `choose id=delete`; `state.confirm` reads `Delete “<title>” for good?` with `confirmLabel` `Delete`. `$I command answer confirm=false` cancels and the row stays; reopen it (`openMenu`, `choose id=delete`) and `answer confirm=true` deletes, toasts `Deleted permanently`, and the row is gone from `db`. Irreversible: drive it on a seed row only.
- **From the item view.** `$I command navigate to=/item/<id>`; `state.controls` lists `archive`, or `restore` and `delete` on an archived item. `$I command click control=archive` → toasts include `Archived`, and `state.controls` gains the toast's `toast-archive:<id>` (its `Undo`) and `dismiss-archive:<id>`. Start `$I click-await control=toast-archive:<id>` immediately after archiving; it clicks inside the toast's roughly 8 s life, and `db` reads `archived` `0`. Driven on the Linux box on 2026-12-05 (item `12`; Undo on item `10`); the exact `click-await` Undo path was redriven on Windows 11 on 2026-12-21.

## Gotchas

- Twin titles (the seed's `archive-*` copies, an item you archived) are why the recipe works by id: `openMenu` and `db` take ids, so twins never collide.
- `Delete all…` asks `Delete all <n> archived items for good?` (`Delete the archived item for good?` for one) with `confirmLabel` `Delete all`, not `Delete`, and toasts `Deleted <n> items permanently` (`Deleted 1 item permanently` for one). It is irreversible and not part of this journey.
- Toasts stack: `Archived` and `Restored to library` can both be on screen, so read `toasts` as "includes". Each toast's `Undo` is its own `toast-<toast id>` control: read the id from `state.controls`.
