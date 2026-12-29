# Grid keyboard browsing

Cards can be browsed from the keyboard. Right/Down move focus forward and Left/Up move it backward through the visible card order. Enter opens the focused card, and Space opens quick preview. Quick preview can open the full detail, trash or restore the item, and close with Escape without losing grid position.

## User path

- Click into the grid or use arrow keys when no text field owns input, then use Enter and Space.
- Quick preview is modal `QuickPreview(<id>)` with Open and Trash/Restore actions; it has no edit, save, or source-action bar.

## Prove it live

Use fixture `demo`.

1. Focus a card, press Right/Left/Up/Down, and inspect focus movement in `qa_get_a11y` or visible focus evidence.
2. Press Space. Inspect quick preview open. Snapshot and audit.
3. Inspect `quick-preview-open-btn` and `quick-preview-trash-btn`. Press Escape and inspect the modal closed while the grid route remained underneath. There is no preview next/previous control in current source.
4. Focus a card again and press Enter. Inspect route `Item(<id>)`.
5. Use narrow and wide viewports when changing visible-order navigation or focus presentation.

## Automated coverage

- `inkling-qa run`: `real_bom_and_keyboard_quick_preview` covers one Right-key focus step, Space opening Quick Preview, and Escape closing it. It only audits the preview action buttons; it does not click them.
- `inkling-qa run`: `detail_prev_next_and_related_jump` covers item stepping after detail is open, not grid focus movement.
- There is no dedicated current test for the full grid arrow matrix, Enter opening the focused card, narrow-viewport grid focus, or Quick Preview button actions; say so when changing them.

## Left out

`qa_get_a11y` does not expose screen-reader focus order as a separate artifact. Use keys plus visible PNG evidence, not assumptions. Arrow movement is linear visible-order movement in current source, not geometric masonry navigation.
