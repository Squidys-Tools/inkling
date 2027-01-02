# Item detail

Opening a card loads its title, body, margin note, pictures, Similar candidates, and article shape into detail state. It resets picture zoom and opens in reading form when saved content exists; an empty note opens ready to write. The stage is kind-specific:

- an image opens on its own picture stage;
- a PDF or video with a local file opens on its pages or player while Read/Watch mode is active;
- a written note opens as its formatted note page;
- a quote opens as a quote stage;
- an article with extracted content and no media stage opens in the editorial Reader;
- other saved items open on their saved page in Read mode and on the editor in Edit mode.

The quiet detail bar used outside the editorial Reader has Back, conditional Prev/Next, source actions when present, Save, Trash/Restore, and Delete forever for archived items. It also has a mode toggle only when the kind has both reading and editing forms; image and quote stages do not. The editorial Reader instead has a minimal Back row plus its floating bottom bar, so it omits Prev/Next, source-action buttons, and Delete forever. Source actions are `detail-open-link-btn`, `detail-copy-link-btn`, and `detail-show-file-btn` only when those sources exist. Back autosaves dirty detail edits and returns to the prior library scope.

Left and Right step to previous and next items in the underlying visible list outside text fields, except while a PDF is open. Ctrl/Cmd+[ and Ctrl/Cmd+] always step; bare `[` and `]` step only in read-only mode. Alt+Left and Alt+Right move through the history of opened items; mouse Back/Forward side buttons use the same history. Delete or Backspace trashes the open item when text input does not own the key. Switching away from a PDF or video stage releases its open file/player resources.

## User path

- Click a card or press Enter on the focused card.
- Controls: `detail-back-btn`, `detail-prev-btn`, `detail-next-btn`, `detail-reader-toggle`, `detail-save-btn`, `detail-archive-btn`, `detail-delete-forever-btn`.
- Editor fields are covered by [edit-note](./edit-note.md); reading stages by [item-reader](./item-reader.md), [item-saved-page](./item-saved-page.md), [image-viewer](./image-viewer.md), [video-player](./video-player.md), and [pdf-viewer](./pdf-viewer.md); Inspector contents by [item-reading](./item-reading.md), [item-note](./item-note.md), and [item-similar](./item-similar.md).

## Prove it live

Use fixture `demo` for navigation and static scenes plus focused tests for media rendering.

1. Click a card by its accessible name. Inspect route `Item(<id>)`, the detail stage, and Inspector.
2. Click `detail-next-btn`, then `detail-prev-btn`; inspect item identity changes in underlying visible order.
3. Open another item from a Similar row or detail navigation, then press Alt+Left and Alt+Right. Inspect history movement rather than list movement.
4. Press Ctrl/Cmd+[ and Ctrl/Cmd+] and compare their behavior with list stepping. When changing mouse input, run the side-button test below.
5. Click Back or press Escape/Ctrl/Cmd+W; inspect return to the prior grid scope. Read mode closes on the first Escape. In a detail text field, the field consumes the first Escape and the second closes detail.
6. For Trash behavior, use the disposable fixture: click `detail-archive-btn`, inspect detail closes and the toast offers Undo, then restore from Trash.
7. Snapshot and audit detail in dark and light themes. Static scenes `detail-article` and `detail-note` prove the two principal reading layouts; `site-pdf` proves a preloaded sample PDF stage.
8. Do not navigate to a nonsense `item:<id>`: current `open_item` ignores missing IDs, so free-form MCP cannot reach the recovery state that way. If changing that fallback, prove it with a focused Rust Runtime state test and record the coverage gap honestly.

## Automated coverage

- `cargo test -p inkling-app --test item_keys`: item stepping, Alt history, keyboard Trash, and selection interactions.
- `cargo test -p inkling-app --test note_page`: nonempty notes open as pages with working to-dos; new empty notes open in the editor.
- `cargo test -p inkling-app --test picture_colors`: measured picture colors appear in the Inspector.
- `cargo test -p inkling-app --test side_buttons`: mouse Back and Forward step through opened-item history and eventually leave detail.
- `cargo test -p inkling-app --test pdf_pages`: PDF pages, thumbnails, zoom, fit, Edit transition, and file release.
- `cargo test -p inkling-app --test video_stage`: invalid video fallback, Edit transition, and player release.
- `cargo test -p inkling-app --test picture_zoom`: picture fit/actual-size zoom.
- `cargo test -p inkling-app --test saved_page`: saved posts, links, videos, PDFs, files, and books open as themselves and can toggle to Edit.
- `inkling-qa run`: `detail_prev_next_and_related_jump` covers detail stepping and Similar jumps.
- `cargo test -p inkling-qa --test permanent_delete` covers delete confirmation.
- Static scenes `detail-article`, `detail-note`, and `site-pdf` cover reading layouts.

## Left out

The interactive demo fixture is kind-poor after its SQLite seed round-trip, so real PDF, video, image, book, and rich post stages are proven by static scenes and focused Runtime tests, not by clicking ordinary demo cards. Actual video codec playback and OS file-manager/browser launches are host integration.
