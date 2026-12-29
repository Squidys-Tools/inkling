# Card actions

A card opens on primary press and opens its context menu on secondary press. The menu can file the card in or out of regular Piles and closes on Escape or after a choice. Image cards can copy their image. Cards can be dragged out as files when they represent files; saved links carry their URL instead. Detail source actions open the web page, copy the link, or show the local file when those sources exist.

## User path

- Secondary press `card-<id>` opens the card menu.
- Pile rows in the menu are `card-menu-pile-<space id>`.
- Drag a card onto `nav-space-<id>` to file it.
- Detail actions are `detail-open-link-btn`, `detail-copy-link-btn`, and `detail-show-file-btn`.

## Prove it live

Free-form MCP cannot right-click by key or query element geometry. For a live secondary press, estimate the card center from a PNG snapshot and divide image pixels by the 2x render scale; otherwise run the focused Rust test. Record that coordinate targeting is weaker evidence than key-based input.

1. In fixture `demo`, choose a visible card in this session.
2. Right-click its coordinates. Inspect the menu in `qa_get_a11y` and snapshot it.
3. Choose a Pile row and inspect membership visibly in that Pile.
4. Reopen the menu, press Escape, and inspect it closed.
5. Drag the card onto another regular Pile row and inspect membership. Repeat the drag and verify it never toggles membership off.
6. Open a link-bearing item and inspect which source actions are present. Do not allow a real browser or file manager to open; use the Rust test for request capture.

## Automated coverage

- `cargo test -p inkling-app --test card_menu`: menu opens on secondary press, closes on Escape, files a card, image-only copy action, file/link drag-out payload, and multi-select drag payload.
- `cargo test -p inkling-app --test arrange`: drag a card onto a Pile, repeated drags never remove it, highlight clears, and the drag does not open the card.
- `cargo test -p inkling-app --test source_actions`: open link, copy link, and show file produce the expected host requests.

## Left out

Real OS drag-out byte transport, clipboard contents, browser launch, and file-manager reveal are host integration. The Runtime tests capture requests without performing them on the user's machine.
