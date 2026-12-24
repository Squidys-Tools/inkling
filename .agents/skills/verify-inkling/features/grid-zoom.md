# Grid card size

The library grid sizes its cards by the `Card size` choice in Settings > Appearance (`small`, `medium`, `large`), and the column count follows the grid's width: a row holds as many cards of that size as fit. Three commands step the choice: **Larger cards** (`Ctrl+=` or `Ctrl++`), **Smaller cards** (`Ctrl+-`) and **Default card size** (`Ctrl+0`, back to `medium`); Cmd on macOS, where they are also View menu items. **Ctrl+wheel** (pinch on a trackpad) steps the same way after enough travel. The choice is the same `cardSize` appearance value the segmented control edits, so it persists across restarts; an older stored `gridColumns` becomes the nearest size (3 → large, 4 → medium, 5 or 6 → small). Status: **driven** on 2026-12-21 on Windows 11 (`largerCards`, two `smallerCards` steps and `resetCardSize`, with Settings readback `large`/`small`/`medium`; the earlier fixed-column interaction was driven on 2026-11-20 and 2026-12-05). Wheel/pinch stepping, width-only column changes and the stored-value migration are unit-tested in `gridZoom.test.ts` and `appearanceModel.test.ts`. Redriven end to end on 2026-12-24 on the Linux instabox: the larger/smaller/reset card-size commands changed and reset the persisted card size, with screenshots at both ends and the Appearance control reflecting the setting.

## Sub-features

- `grid-zoom-larger` `Ctrl+=` (or `Ctrl++`) steps to the next larger size, so fewer columns.
- `grid-zoom-smaller` `Ctrl+-` steps to the next smaller size, so more columns.
- `grid-zoom-reset` `Ctrl+0` returns to `medium`.
- `grid-zoom-wheel` `Ctrl+wheel`/`Ctrl+pinch` accumulates deltas into one step at a time.
- `grid-zoom-width` resizing the window or opening the sidebar changes the column count without changing the size.
- `grid-zoom-ignore` an open modal dialog or an inert (covered) grid does not step.

## How to get to it (user POV)

- On a grid view (Everything, search results, a Space or the Trash), hold **Ctrl** — **Cmd** on macOS — and press **-**/**+**/**=**/**0**, or scroll while holding it (the wheel handler takes Ctrl or Cmd on every platform). The card size steps between `small`, `medium` and `large`; the same value shows under Settings > Appearance > **Card size**.

## Driving it through the app

Preconditions: seeded library, on `/`. The commands are answered by `Grid.tsx`, so a grid view must be mounted: an item view, a form, or an empty or error scope does not step, and neither does a covered page's grid, which is `inert`. An open modal declines every command.

- **Step.** `$I command largerCards`, `$I command smallerCards`, `$I command resetCardSize`; or the keys: `$I command press key=- mod=true` (smaller), `press key== mod=true` (larger), `press key=0 mod=true` (reset). `mod` is Ctrl, Cmd on macOS. Unlike the old column zoom, the keys also work while the search field or the add tile has focus. `$I snap <name>` between steps shows the cards resizing.
- **Read the result.** `$I command navigate 'to=/?settings=appearance'`, then `state.controls` gives `appearance-card-size` with its `value`. `$I command back` closes the sheet; send steps only after it has closed.
- **Columns.** The count is `round((width + 12) / (target + 12))` for a target of 190, 260 or 340 px, capped so no card is narrower than 216 px, and never under one. At 1440 wide with the sidebar open, medium shows four columns and small five.

## Gotchas

- Steps clamp at `small` and `large`: a `smallerCards` at `small` changes nothing; don't read a no-change as failure.
- Bare `+` needs Shift on a US layout, so the `Ctrl++` binding arrives as `ctrl+shift+=`; the hotkey table maps it to Larger cards. On macOS the View menu answers Cmd+= and the renderer answers Cmd++.
- `accumulateWheel` folds wheel deltas into one step after a threshold, so a single wheel tick may do nothing by design.
- The value lives in renderer `localStorage` (the `appearance` blob), not `app_settings`, and the whole path is DOM-level — it works in the web preview too.
