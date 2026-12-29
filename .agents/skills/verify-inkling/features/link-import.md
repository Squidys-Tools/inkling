# Import links

The Import tab accepts pasted URLs, Markdown links, Netscape HTML bookmarks, and Pocket, Raindrop, Instapaper, or Readwise CSV rows. It deduplicates pages already in the library, imports valid links as cards, keeps imported folders, tags, and notes in the Inspector, and can undo the last import. Choosing a bookmark file from Capture or Settings asks before importing; pasted text imports directly.

## User path

- Open Capture, choose Import, paste into `capture-import-urls`, then click `capture-submit-btn` (`Import Bookmarks`).
- Or use Settings, Library, `settings-import-file-btn` for a bookmark export file.
- If a last import exists, `settings-undo-import-btn` asks before removing it.

## Prove it live

Use fixture `empty`.

1. Open Capture with Ctrl/Cmd+L, click `capture-tab-Import`, then click `capture-submit-btn` empty. Inspect the validation error.
2. Paste two distinct valid URLs into `capture-import-urls`, one repeated twice. Save.
3. Inspect modal closed, two new active cards, SQLite active count 2, and a success toast.
4. Open one imported card and inspect the article-like detail. Snapshot and audit.
5. In a demo or Pile-scoped run, repeat inside a regular Pile and verify imported cards land in that Pile.

For file-format coverage, use the automated test below. The free-form harness cannot answer the OS file picker.

## Automated coverage

- `cargo test -p inkling-qa --test link_import`: real Runtime + SQLite proof for a Netscape HTML file import, folders, tags, imported notes, restart persistence, and undo preserving an edited item. It does not cover pasted text, CSV, or duplicate skipping.
- `inkling-qa run`: `bookmarks_html_import_and_margin_note` covers imported metadata in the UI and its searchability.
- `inkling-qa run`: `capture_validation_and_sqlite_persistence` covers pasted multi-URL import.
- `inkling-qa run`: `pile_capture_and_url_hardening` covers duplicate skipping in pasted import.
- `cargo test -p inkling-bookmarks` covers CSV, Markdown, Netscape parser formats and limits. CSV/Markdown files have no current end-to-end UI import test; say so when changing them.

## Left out

The native file picker and malformed real-world exports are not driven through free-form MCP. Parser edge cases belong in `inkling-bookmarks` tests. Undo of a pasted import depends on the same stored `last_import` path as file import.
