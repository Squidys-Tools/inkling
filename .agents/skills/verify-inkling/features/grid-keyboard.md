# Grid keyboard browsing

Cards can be browsed from the keyboard by where they sit in the masonry, not by flat list order. The first arrow key focuses the first visible card. Up and Down stay in the current column and choose the nearest card vertically. Left and Right move to the nearest populated neighboring column and choose the card closest to the current card's vertical middle. Home and End go to the first and last visible cards and scroll them into view.

Enter opens the focused card. Space opens quick preview and Space closes it. Quick preview is a compact modal with kind, title, source, an optional picture, scrollable body or description, Close, Open in Detail, and Trash/Restore; it has no edit, save, source-action, or next/previous buttons. Inside quick preview, Left and Right step through the visible cards in order and stop at the ends, Enter opens the previewed item, and closing leaves keyboard focus on the last previewed card. Quick preview can open full detail, trash or restore the item, and close without losing grid position. Trashing or restoring from it closes the modal and clears focused-card state.

Shift with an arrow selects from the starting card through the card reached. Ctrl/Cmd+Arrow keys do not move grid focus; text fields, search, modals, and item/shuffle routes own their own keys.

## User path

- Use arrow keys when the grid route is showing and no text field, search, modal, or command modifier owns input.
- Quick preview is modal `QuickPreview(<id>)` with `quick-preview-open-btn`, `quick-preview-trash-btn`, `quick-preview-cancel-btn`, and `quick-preview-close-btn`; it has no edit, save, or source-action bar.

## Prove it live

Use fixture `demo`.

1. Press Right, then Down, Up, Right, and Left. Inspect focus movement in `qa_get_a11y` or visible focus evidence. Do not expect linear visible-order movement when columns have different heights.
2. Press Home and End and inspect the first/last cards. Use narrow and wide viewports when changing masonry navigation.
3. Press Space. Inspect quick preview open. Snapshot and audit.
4. Press Right and Left inside the preview and inspect the previewed item changes, stopping at the first card. Press Space and inspect the modal closed while grid focus remains on the last previewed card.
5. Reopen preview, press Enter, and inspect route `Item(<id>)`.
6. For action buttons, click `quick-preview-trash-btn` only in the disposable fixture or use the focused Runtime proof; Escape and `quick-preview-cancel-btn` close without opening detail.

## Automated coverage

- `cargo test -p inkling-app --test grid_keys`: geometric column/neighbor movement, Home/End scrolling, Enter, Shift+arrow selection, Space preview toggle, and selection reset on a new search/filter.
- `cargo test -p inkling-app --test quick_preview`: preview stepping in visible order, end stopping, Space close, focus retention, and Enter opening.
- `inkling-qa run`: `real_bom_and_keyboard_quick_preview` covers one Right-key focus step, Space opening Quick Preview, and Escape closing it. It only audits the preview action buttons; it does not click them.
- `inkling-qa run`: `detail_prev_next_and_related_jump` covers item stepping after detail is open, not grid focus movement.

## Left out

`qa_get_a11y` does not expose screen-reader focus order as a separate artifact. Use keys plus visible PNG evidence, not assumptions. Quick Preview action clicks have no dedicated automated test beyond the broad live audit; drive them live in a disposable fixture when changing them.
