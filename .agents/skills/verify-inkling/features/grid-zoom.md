# Grid column zoom

The library grid zooms between the `Grid columns` choices in Settings > Appearance: **Ctrl+=** / **Ctrl++** shows fewer columns, **Ctrl+-** shows more, **Ctrl+0** resets to the default. **Ctrl+wheel** (pinch on a trackpad) steps the same way after enough travel. The choice is the same `gridColumns` appearance value the segmented control edits, so it persists across restarts. Status: **driven** on 2026-11-20 on the Linux box (`Ctrl+-` 4→5, `Ctrl+=` 5→4, `Ctrl+0` back to default — each read back on the Appearance panel). Not driven: the wheel path (needs `--headed` wheel input), the `+` alias (same handler as `=`), and the ignore-rules (editable fields, open dialogs, inert pages).

## Sub-features

- `grid-zoom-more` `Ctrl+-` steps to the next higher column count.
- `grid-zoom-fewer` `Ctrl+=` (or `Ctrl++`) steps to the next lower.
- `grid-zoom-reset` `Ctrl+0` returns to the default `4`.
- `grid-zoom-wheel` `Ctrl+wheel`/`Ctrl+pinch` accumulates deltas into one step at a time.
- `grid-zoom-ignore` keys inside editable fields, open modal dialogs or inert pages do not zoom.

## How to get to it (user POV)

- On a grid view (Everything, search results, a Space or the Trash), hold **Ctrl** — **Cmd** on macOS — and press **-**/**+**/**=**/**0**, or scroll while holding it (the wheel handler takes Ctrl or Cmd on every platform). The columns step between `3` and `6`; the same value shows under Settings > Appearance > **Grid columns**.

## Driving it through the app

Preconditions: seeded library, on `/` (the listener lives in `Grid.tsx`, so a grid view must be mounted: an item view, a form, or an empty or error scope does not zoom, and neither does a covered page's grid, which is `inert`). `Grid.tsx` also ignores the keys while focus is in an editable element or a modal is open: `state.focus` must not be a textbox (the add tile, the search field) and `dialogs` must be empty, or the keys do nothing.

- **Zoom.** `$I command press key=- mod=true` shows one more column, `press key== mod=true` one fewer, `press key=0 mod=true` resets to `4`. `mod` is Ctrl, Cmd on macOS. `$I snap <name>` between steps shows the cards resizing.
- **Read the result.** `$I command navigate 'to=/?settings=appearance'`, then `$I snap <name>`: exactly one of `Grid columns` `3`/`4`/`5`/`6` is selected. `$I command back` closes the sheet; send zoom keys only after it has closed.
- **Proof.** Baseline `4` → `press key=- mod=true` → `5`; `press key== mod=true` → `4`; `press key=- mod=true` then `press key=0 mod=true` → `4` (reset is only distinct when the value is off default). Driven through the app on the Linux box on 2026-12-05 (`Ctrl+-` → `5`).

## Gotchas

- Steps clamp at the ends of `appearanceOptions.gridColumns` (3..6) — a `ctrl+minus` at `6` changes nothing; don't read a no-change as failure.
- Bare `+` needs Shift on a US layout, so the `Ctrl++` binding arrives as `ctrl+shift+=`; `zoomKey` maps it to the same `fewer` step. `$I command press key== mod=true shift=true` reaches it (driven 2026-12-05: 4 → 3).
- `accumulateWheel` folds wheel deltas into one step after a threshold, so a single wheel tick may do nothing by design.
- The value lives in renderer `localStorage` (the `appearance` blob), not `app_settings`, and the whole path is DOM-level — zoom works in the web preview too.
