# Card actions

A card opens on primary press and opens its context menu on secondary press. If the pressed card is part of a multi-selection, menu filing/copy/trash actions act on all selected cards; otherwise they act on that card. The menu closes on Escape or after a choice.

For one card the menu can include Open, Open original for web-backed items, Copy link, Copy image for an image item, and Show in folder for a file-backed item. Every menu can file its targets in or out of regular Piles through checked rows. Inside the open Trail it offers Remove from that Trail; elsewhere, for items previously excluded, it offers Add back to that Trail. Archived items use Restore instead of Move to Trash, and one archived item also has Delete permanently.

Cards can be dragged onto sidebar Piles. Inside the window a drag files all selected cards when the dragged card is selected. Dragging out of the window carries real file assets for file-backed kinds, otherwise the first web URL. Detail source actions open the web page, copy the link, or show the local file when those sources exist.

## User path

- Secondary press `card-<id>` opens the card menu.
- Pile rows are `card-menu-pile-<space id>`; Trail rows are `card-menu-trail-remove` and `card-menu-trail-add-<trail id>`.
- Other rows include `card-menu-open`, `card-menu-open-link`, `card-menu-copy-link`, `card-menu-copy-image`, `card-menu-show-file`, `card-menu-archive`, and `card-menu-delete`.
- Drag a card onto `nav-space-<id>` to file it.
- Detail actions are `detail-open-link-btn`, `detail-copy-link-btn`, and `detail-show-file-btn`.

## Prove it live

Free-form MCP cannot right-click by key. For a live secondary press, read the current `card-<id>` rectangle from `qa_get_a11y`, subtract any enclosing scroll offset, and right-click its center. If the rectangle is absent or ambiguous, estimate the center from a PNG snapshot and divide image pixels by the 2x render scale; otherwise run the focused Rust test. Record that coordinate targeting is weaker evidence than key-based input.

1. In fixture `demo`, choose a visible card in this session.
2. Right-click its coordinates. Inspect the menu in `qa_get_a11y` and snapshot it.
3. Choose a Pile row and inspect membership visibly in that Pile. Choose it again and inspect the reverse; filing toasts offer Undo when membership changed.
4. Reopen the menu, press Escape, and inspect it closed.
5. Drag the card onto another regular Pile row and inspect membership. Repeat the drag and verify it never toggles membership off.
6. When changing Trail exclusion, open a Trail, use its card menu Remove row, and verify the item disappears while remaining in Everything. Use Undo or the Add back row outside the Trail and verify it returns.
7. Open a link-bearing item and inspect which source actions are present. Do not allow a real browser or file manager to open; use the Rust test for request capture.

## Automated coverage

- `cargo test -p inkling-app --test card_menu`: menu opens on secondary press, closes on Escape, files a card, image-only copy action, file/link drag-out payload, and multi-select drag payload.
- `cargo test -p inkling-app --test trails`: Remove from Trail, Undo, Add back elsewhere, and exclusion persistence through Trail delete/undo.
- `cargo test -p inkling-app --test arrange`: drag a card onto a Pile, repeated drags never remove it, highlight clears, and the drag does not open the card.
- `cargo test -p inkling-app --test trash`: one archived card's Delete permanently menu item asks before removal.
- `cargo test -p inkling-app --test source_actions`: open link, copy link, and show file produce the expected host requests.

## Left out

Real OS drag-out byte transport, clipboard contents, browser launch, and file-manager reveal are host integration. The Runtime tests capture requests without performing them on the user's machine. Multi-card Copy links has source coverage but no dedicated current Runtime click test; say so when changing it.
