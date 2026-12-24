# Grid keyboard browsing and quick preview

The masonry grid is one Tab stop. Once a card has focus, the arrow keys move by where cards sit on screen, not by list order: Up and Down stay in the column, Left and Right take the nearest card beside the current card's middle, and Home/End jump to the first/last drawn card. Enter opens the focused card. Space opens **Quick preview**, a modal look at the card's artwork, title, kind, source and date without leaving the grid. Inside the preview **←**/**→** step through the grid's order, **Enter** or **Open** opens the shown item, and Space, Escape or **Close preview** closes it. Closing returns focus to the card; opening the item does not. The item view's Left/Right keys step through the same grid order when nothing in the view owns those keys. Status: **driven** on 2026-12-21 on Windows 11 (card focus, spatial arrows, Home/End, quick preview open/step/open/close, and item stepping). Redriven end to end on 2026-12-24 on the Linux instabox: card focus, spatial arrows, quick preview with stepping and opening, and item stepping.

## Sub-features

- `grid-keys-focus` the grid keeps one Tab stop on the current card, moving it to the first drawn card when that one scrolls out.
- `grid-keys-move` bare arrows move by masonry position; Home/End move to the ends. A modifier leaves the key to its other meaning, so Alt+Left is still Back.
- `grid-keys-open` Enter opens the focused card and Space previews it.
- `quick-preview-step` Left/Right or the `previousItem`/`nextItem` commands step the preview through the grid's order, loading more cards before the end.
- `quick-preview-open` Enter or `preview-open` opens the shown item.
- `quick-preview-close` Space, Escape or `close-preview` closes the dialog and returns focus to the previewed card.
- `item-grid-step` Left/Right on an item view move to the previous/next item in the grid underneath, except in text, players, menus and other arrow-owning controls.

## How to get to it (user POV)

- Tab into the grid, move with the arrow keys, and press **Space** to look at a card or **Enter** to open it. In the preview use **←**/**→** to browse, **Enter** to open, and **Space** or **Esc** to go back to the grid.

## Driving it through the app

Preconditions: seeded library. A grid with several heights makes spatial movement visible; the seeded Smart Space `/space/seed-smart-kyoto` is compact enough that `state.cards` lists every card.

- **Reach card focus in the harness.** A person's Tab path depends on the surrounding browser UI, and headless Windows can refuse direct OS focus delivery. The proven driver path is to click the card's selection control, then Shift+Tab onto the card: `$I command click control=select-seed-article-bus-pass`, then `$I command press key=Tab shift=true`. `state.focus` becomes `{article, Article: Kyoto bus day pass: is it still worth it?}`. The click also selects the card; run `$I command clearSelection` afterward when selection would interfere, or use that state as the start of [multi-select](./multi-select.md).
- **Move spatially.** `$I command press key=ArrowDown` moves from the bus-pass article to the card below it in the same lane (`Note: Packing list for Kyoto` in the 2026-12-21 seeded layout); `key=ArrowRight` moves to the nearest card in the next lane; `key=Home` returns to `Article: Kyoto bus day pass: is it still worth it?`; `key=End` reaches `Image: Kiyomizu-dera, around 1890`. Assert `state.focus`, not card order: masonry order and visual position differ. `$I snap <name>` after at least one move.
- **Open quick preview.** Use a literal space key, `$I command press 'key= '`. `state.dialogs` is the item title, `focus` is that dialog, and the only controls are `close-preview` and `preview-open`. `$I snap <name>`.
- **Step and open.** `$I command press key=ArrowLeft` or `key=ArrowRight` changes the dialog title to the previous/next card in grid order (from Kiyomizu, Left reached the rail-pass PDF in the seeded Kyoto Space). `$I command press key=Enter` opens the shown item; `state.route` is `/item/<id>`. `click control=preview-open` is the same open action.
- **Close.** From quick preview, `$I command press 'key= '`, `$I command press key=Escape`, or `$I command click control=close-preview` closes it. Read `state` until `dialogs` is empty; focus returns to the card when the preview was not opened into an item.
- **Step the item view.** On `/item/<id>`, `$I command press key=ArrowRight` opens the next item in the grid order and `key=ArrowLeft` the previous one. `$I command back` returns to the grid, with focus back on the card the item came from.

## Gotchas

- `key=Space` is not accepted by `$I command press`: the hotkeys table uses `Space` as its own label, while the press API takes a `KeyboardEvent.key`, whose space value is one literal space. Quote it as `'key= '` in Bash.
- The grid answers arrows only when the event target is the card itself. Keys aimed at a button, field, menu, player or the quick preview follow that surface's own meaning.
- Shift+Arrow extends the selection while it moves; see [multi-select](./multi-select.md). Ctrl/Cmd or Alt with an arrow is not a grid move.
- `quickPreview` toggles: with the preview already open, the command closes it. The command uses the focused card when there is one, otherwise the grid's current Tab stop.
- `state.cards` is empty while quick preview is open because the grid behind the modal is hidden from the state reader. The preview's title is in `dialogs`.
