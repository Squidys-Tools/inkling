# Shuffle

Shuffle is a rediscovery deck over active items. Current source cycles deterministically through active library order; it does not randomize the deck. It shows one card at a time with previous, open, trash, and next controls. Right and Left move through the deck, Enter opens the current item, and empty libraries show a way to add something.

## User path

- Click `nav-shuffle` or press the shortcut shown in the shortcuts sheet.
- Controls: `shuffle-prev-btn`, `shuffle-open-btn`, `shuffle-trash-btn`, `shuffle-next-btn`.

## Prove it live

Use fixture `demo`.

1. Click `nav-shuffle`; inspect route Shuffle and one active card.
2. Click next twice and previous once; inspect visible item identity changes in state or PNG according to the current deterministic active-library order.
3. Press Right and Left and inspect the same keyboard behavior.
4. Press Enter or click `shuffle-open-btn`; inspect item detail. Return to Shuffle.
5. Trash the current card and inspect it leaves the active deck. Snapshot and audit. The fixture is disposable.
6. In fixture `empty`, open Shuffle and inspect the empty state and `shuffle-empty-add`.

## Automated coverage

- `inkling-qa run`: `multiselect_shuffle_and_trash_lifecycle` covers Shuffle with Trash.
- `inkling-qa run`: `pinned_selection_narrow_viewport_and_shuffle_keys` covers Shuffle keyboard behavior. Its narrow-layout audit happens before it enters Shuffle, so narrow Shuffle layout itself is not covered.
- Static scene `shuffle` covers the visual deck.

## Left out

The deck order is deterministic in current source. If random ordering is introduced, do not use one exact card order as a pixel oracle; prove control behavior and changed item identity.
