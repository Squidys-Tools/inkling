# Shuffle

Shuffle is a rediscovery run over active items, never Trash. Starting a run draws up to 20 unique items at random; order is not deterministic active-library order. A run can cover the whole library or one Pile or Trail. Moving through it does not wrap: Previous stops at the first card, and one step past the last card shows a closing card.

The stage shows one item at a time with kind, position, title, picture or words, source, and saved date. Controls include Previous, Open item, Add to Pile, Move to Trash or Restore, Next, and Done. Pile rows are `shuffle-pile-<space id>` and their labels say Add to or Remove from that Pile. Trashing advances the run and its toast Undo can bring the item back; if the run later reaches that archived item, the control is Restore. Opening an item and closing detail with Back or Escape preserves the same run and index; navigating to Shuffle again starts a new draw. Done returns to the route Shuffle was started from.

Keyboard: Right or `k` next, Left previous, Enter open, Delete/Backspace or `a` trash, `s` opens the Pile picker, and Escape closes the picker or finishes Shuffle. These letter keys are active but not listed in the shortcuts sheet.

## User path

- Click `nav-shuffle`, press Ctrl/Cmd+Shift+S or Ctrl/Cmd+2, or use View, Shuffle.
- Right-click a sidebar Pile or Trail and choose `space-menu-shuffle` for a scoped run.
- Controls: `shuffle-prev-btn`, `shuffle-open-btn`, `shuffle-pile-btn`, `shuffle-trash-btn` or `shuffle-restore-btn`, `shuffle-next-btn`, `shuffle-done-btn`.
- Closing card: `shuffle-done-card`, `shuffle-library-btn`, `shuffle-again-btn`.

## Prove it live

Use fixture `demo`.

1. Click `nav-shuffle`; inspect route Shuffle and one active card. Do not require a particular first item because the draw is random.
2. Click Previous at the start and inspect the index does not move backward. Click Next twice and Previous once; inspect visible item identity and position changes.
3. Press Right and Left and inspect the same keyboard behavior. Press `k` once if changing letter-key behavior.
4. Press Enter or click `shuffle-open-btn`; inspect item detail. Close detail with Back or Escape and inspect the same run and index rather than a redraw.
5. Open the Pile picker and file the current item in a Pile. Inspect membership and the filing toast. Use Undo if testing reversal.
6. Trash the current card and inspect the run advances. Click the toast Undo; inspect the item is active again.
7. Step to one past the last card in a short controlled run if practical; otherwise use the Runtime test. Inspect `shuffle-done-card`, Back to library, and Shuffle again.
8. Snapshot and audit. The fixture is disposable.
9. In fixture `empty`, open Shuffle and inspect the empty state and `shuffle-empty-add`.

## Automated coverage

- `cargo test -p inkling-app --test shuffle`: random run construction and uniqueness, no wrapping at the start, closing card, Escape return, trash/Undo, open-and-return preserving run/index, scoped Pile shuffle, filing from Shuffle, and returning to the originating Space.
- `inkling-qa run`: `multiselect_shuffle_and_trash_lifecycle` covers Shuffle with Trash.
- `inkling-qa run`: `pinned_selection_narrow_viewport_and_shuffle_keys` covers Shuffle keyboard behavior. Its narrow-layout audit happens before it enters Shuffle, so narrow Shuffle layout itself is not covered.
- Static scene `shuffle` covers the visual deck.

## Left out

Do not use one exact card order as a pixel oracle; the run is random. Prove control behavior, uniqueness, position, and changed item identity. Scoped Trail shuffle depends on the same Trail membership limits as search; the interactive fixture has no backend job worker or embedding model.
