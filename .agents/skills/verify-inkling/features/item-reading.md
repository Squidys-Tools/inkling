# Item text

The Inspector shows text read from a picture or PDF, or a link's description, when that text is not already the main stage content. Notes, quotes, and items with body text on stage do not repeat it there. The panel is selectable, scrollable, capped at 20,000 characters, and ends with an ellipsis when truncated.

The Inspector uses the open item when detail is open; otherwise it uses the first selected card. It also shows the item heading, measured color swatches except for quotes, imported source metadata, Pile membership rows, Details rows, Similar items when present, and Save/Trash footer actions for the open item. Details currently include Type, From, and image dimensions when metadata has positive width and height.

## User path

- Open an item or select one card with the Inspector visible.
- Text panel key: `inspector-item-text`; Details table: `inspector-details-table`; palette row: `inspector-palette`; imported section: `inspector-imported`.

## Prove it live

1. In fixture `demo`, open a PDF-like or image item if the current interactive seed exposes one. Because the seed is kind-poor, use a static scene or focused fixture when the feature depends on real OCR/PDF text.
2. Inspect `inspector-item-text`, scroll it, and select/copy behavior visually. Do not use the real clipboard.
3. Toggle Inspector closed and open with Ctrl/Cmd+Alt+I or `inspector-toggle`; inspect state.
4. Select one card without opening it and inspect the same panel follows that selection.
5. When changing truncation, use a generated long fixture or Rust test and check the 20,000-character cap.
6. For imported links, inspect `inspector-imported` shows source app, folder breadcrumbs, tags, and imported note separately from the person's margin note.

## Automated coverage

- `cargo test -p inkling-app --test item_text`: injected PDF OCR text appears in Inspector. Link text, suppression when stage body text exists, and the 20,000-character truncation are implemented but not covered by that test; say so when changing them.
- `cargo test -p inkling-app --test picture_colors`: measured image colors appear as swatches.
- `cargo test -p inkling-app --test pdf_pages`: PDF stage plus Edit transition; extracted text backend behavior is separate.
- `cargo test -p inkling-qa --test link_import`: imported folder/tag/note metadata persists and is searchable; inspect its panel presentation live or statically when changing it.
- `inkling-qa run`: `margin_note_search_and_file_filter` covers margin-note search, not this text panel.

## Left out

Real OCR quality, PDF extraction quality, image decoding, and background extraction timing are backend/machine coverage. The interactive fixture has no job worker, so do not infer them from demo cards.
