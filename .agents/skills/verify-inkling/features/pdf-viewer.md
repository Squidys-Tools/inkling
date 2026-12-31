# PDF viewer

A saved PDF with a local file opens on rendered pages inside Detail while Read mode is active. Pages are decoded and rasterized off the render thread, one drawing at a time. Ordinary pages are drawn around 1520 pixels across, zoomed pages up to 3040, and thumbnails around 128 pixels across. Only visible pages are requested; switching to Edit or leaving the stage closes the reader and releases file/page state.

The viewer fits pages to available width by default. Zoom steps are 25 percentage points from 50% through 300%; the center button shows the current percent and resets to fit width (100%). Buttons are keyed by signed step: `pdf-zoom--1`, `pdf-zoom-0`, and `pdf-zoom-1`. Ctrl/Cmd+-, Ctrl/Cmd+=, and Ctrl/Cmd+0 use the same PDF zoom while a PDF is open instead of changing card density. Multi-page PDFs show `detail-pdf-rail`; each `pdf-thumb-<index>` scrolls `detail-pdf-scroll` to its page. Pages are `pdf-page-<index>-<path>` and expose accessible labels such as `Page 1 of 2`. An unreadable PDF keeps the card's fallback picture/text and says it cannot be shown rather than disappearing.

## User path

- Open a PDF item. Toggle back to text/metadata with `detail-reader-toggle` (`Edit`).
- Zoom controls are in the small page bar; thumbnails are in the left rail for multi-page documents.

## Prove it live

The interactive demo fixture currently turns PDF rows into notes during its SQLite seed round-trip, so do not use it for live PDF proof. Use the static preloaded scene and the Runtime test.

1. Render static scene `site-pdf`; inspect rendered pages, thumbnails, current-page state, zoom bar, and layout at the scene viewport.
2. Run `cargo test -p inkling-app --test pdf_pages` when changing viewer behavior. It uses a small temporary two-page PDF and proves page/thumbnail rendering, zoom math, thumbnail scrolling, Edit transition, and resource release.
3. If building an interactive fixture for a PDF, verify the asset path stays inside the disposable library and do not use files from the user's real library.
4. Snapshot and audit the viewer in both themes when changing layout or colors.

## Automated coverage

- `cargo test -p inkling-app --test pdf_pages`: the authoritative Runtime proof listed above.
- Static scene `site-pdf`: preloaded real multi-page sample rendering.
- `cargo test -p inkling-app --test item_keys`: item stepping coverage; keymap source is authoritative for the current bare-arrow PDF exclusion.
- `cargo test -p inkling-app --test item_text`: extracted PDF/OCR text appears in the Inspector when present.
- Backend extraction/OCR is separate coverage in `inkling-jobs` and does not prove page rendering.

## Left out

The Runtime test uses blank pages, so it proves pipeline and layout rather than text/vector rendering quality. Static `site-pdf` is the visual proof. Large-document memory behavior and exotic PDF compatibility need targeted performance or corpus testing outside the free-form pass.
