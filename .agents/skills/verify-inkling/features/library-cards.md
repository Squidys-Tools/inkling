# Library cards

Cards are editorial objects, not one generic row. Article, Note, Quote, Image, PDF, Book, Video, Post, and File each have their own composition, palette, metadata, and fallback art. Sample cards can use richer imagery. Real cards fall back deterministically when thumbnails or extracted text are missing. The samples banner can be dismissed and removing samples never removes user items.

## User path

- Cards appear in Everything, Piles, Trails, and Trash. Quick preview shows selected item content, not the full editorial card composition.
- Press a card to open it. Secondary press opens its menu. `card-select-<id>` toggles selection.

## Prove it live

The interactive demo fixture round-trips through SQLite and currently loses much of its per-kind richness. Use it for workflow proof and static scenes for editorial rendering.

1. Run `target/debug/inkling-qa snap --app-bin target/debug/inkling-app --out-dir <out>`.
2. Inspect the `demo` scene dossier and PNG: every kind, long titles, missing art, and card metadata.
3. Compare a changed PNG with `target/debug/inkling-qa diff <before> <after>` when the change is visual.
4. In a live demo session, click one card by accessible name, inspect detail, return, and audit the grid.

## Automated coverage

- Static scenes `demo`, `light`, and `high-contrast-dark`: full editorial matrix and theme contrast. Static scene `shuffle` covers the single-card deck treatment.
- `inkling-qa run`: `stress_180_cards_and_native_menus` covers dense real-note grid layout.
- `inkling-qa run`: `real_bom_and_keyboard_quick_preview` covers opening and closing quick preview, not per-kind card rendering.
- `inkling-qa run`: `samples_banner_and_removal` covers sample removal.
- `cargo test -p inkling-app --test saved_cards`: cards read back with the right words after SQLite reload.

## Left out

Real image decoding, palette extraction, thumbnails, and PDF/page previews depend on background jobs and fixture assets. Static scenes prove layout, not extraction quality.
