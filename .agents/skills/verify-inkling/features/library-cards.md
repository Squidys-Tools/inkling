# Library cards

Cards are editorial objects, not one generic row. Article, Note, Quote, Image, PDF, Book, Video, Post, and File each have their own composition, metadata, and fallback art. Sample cards can use richer imagery. Real cards fall back deterministically when thumbnails or extracted text are missing.

Every card has a date line keyed `card-date-<id>`. Active cards use their saved time: `Just now`, `Today`, a date in the current year, or a date with year. Posts use the post's own date in their content, so their card line is explicitly `Saved ...`. In Trash the line uses the last write and reads `Trashed ...`.

A post card can show its own media grid, avatar, reply line, link card, quoted post and quoted media, and poll choices with percentages. Media paths outside the item's own asset folder are not drawn. Colors measured from a picture do not tint the card; they appear as Inspector swatches and feed color search. The samples banner can be dismissed and removing samples never removes user items.

The first grid cell can be the direct add input in populated Everything, Pile, and Trail grids outside Trash and search; see [add a note or link from the grid](./add-tile.md).

## User path

- Cards appear in Everything, Piles, Trails, and Trash. Quick preview shows selected item content, not the full editorial card composition.
- Press a card to open it. Secondary press opens its menu. Hover or keyboard focus reveals `card-select-<id>`; the circle stays visible while selection mode exists.

## Prove it live

The interactive demo fixture round-trips through SQLite and currently loses much of its per-kind richness. Use it for workflow proof and static scenes for editorial rendering.

1. Run `target/debug/inkling-qa snap --app-bin target/debug/inkling-app --out-dir <out>` for the default matrix. For editorial richness also render `--scenes site-library,site-detail,site-quote` into a second output directory.
2. Inspect `site-library` for every kind, long titles, sample imagery, post structure, date lines, and card metadata. Inspect the default `demo` scene for the baseline grid, missing-art fallbacks, and theme composition.
3. Compare a changed PNG with `target/debug/inkling-qa diff <before> <after>` when the change is visual.
4. In a live demo session, click one card by accessible name, inspect detail, return, and audit the grid.
5. When changing Trash dates, archive one disposable card, open Trash, and inspect its `Trashed ...` line in the accessibility tree or PNG.

## Automated coverage

- Static scenes `site-library`, `demo`, `light`, and `high-contrast-dark`: editorial card composition and theme contrast. `site-library` is not in the default snap matrix; pass `--scenes` for it. Static scene `shuffle` covers the single-card deck treatment.
- `cargo test -p inkling-app --test post_cards`: quote and poll rendering, own-folder media protection, avatar/link/reply/post-media presentation. The verified mark has no dedicated current visual or Runtime test; say so when changing it.
- `cargo test -p inkling-app --test picture_colors`: measured image colors appear as Inspector swatches.
- `cargo test -p inkling-app --test trash`: trashed cards expose their Trashed date line.
- `inkling-qa run`: `stress_180_cards_and_native_menus` covers dense real-note grid layout.
- `inkling-qa run`: `real_bom_and_keyboard_quick_preview` covers opening and closing quick preview, not per-kind card rendering.
- `inkling-qa run`: `samples_banner_and_removal` covers sample removal.
- `cargo test -p inkling-app --test saved_cards`: cards read back with the right words after SQLite reload.

## Left out

Real image decoding, palette extraction quality, thumbnails, PDF/page previews, and post extraction depend on background jobs and fixture assets. Static scenes prove layout, not extraction quality.
