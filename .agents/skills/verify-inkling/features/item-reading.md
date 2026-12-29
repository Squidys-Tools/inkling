# Item text in the Inspector

Supplemental item text appears in the Inspector beside the item when that text is not already on the stage. For images this is the caption first, or OCR only when it looks word-like; for PDFs it is extracted text; for other kinds it is the stored description. The panel caps very long text at 20,000 characters, keeps it selectable, and does not duplicate note, quote, or article body text.

## User path

- Open an image, PDF, or file item and open the Inspector.
- The text block is `inspector-item-text`.

## Prove it live

The interactive demo fixture currently round-trips image, PDF, and file rows as notes, so it is not a valid live fixture for this feature. Do not invent OCR text there.

1. Render static scene `site-pdf` when changing presentation; inspect its tree JSON and PNG.
2. Run the focused Runtime test below for content presence.
3. If a future fixture preserves file kinds and seeded `info_text`, open one, inspect `inspector-item-text`, snapshot, and audit scroll/clipping.

## Automated coverage

- `cargo test -p inkling-app --test item_text`: seeded PDF OCR text appears in `inspector-item-text`.
- `crates/inkling-ocr`, `crates/inkling-pdf`, and `crates/inkling-ingest` tests cover extraction quality and failure partials.
- Static `site-pdf` and `detail-*` scenes cover detail/Inspector layout, not extraction quality.

## Left out

Real OCR/model inference, PDF parser coverage, and extraction job timing are backend concerns. The panel displays what is already stored; it does not start extraction itself.
