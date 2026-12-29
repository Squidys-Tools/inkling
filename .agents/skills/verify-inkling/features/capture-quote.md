# Capture a quote

Quick Capture's Quote tab saves a passage with optional attribution and source URL. The quote itself is required. Quote cards have their own editorial presentation and open on a quote stage.

## User path

- Press Ctrl/Cmd+Shift+Q or open Capture and choose the Quote tab.
- Text: `capture-quote-text`. Attribution: `capture-quote-attribution`. Source URL: `capture-quote-url`. Save: `capture-submit-btn`.

## Prove it live

Use fixture `empty`.

1. Press Ctrl/Cmd+Shift+Q; inspect `Capture(Quote)`.
2. Click `capture-submit-btn` empty; inspect the validation error and open modal.
3. Type `Less, but better.` in `capture-quote-text`, `Dieter Rams` in `capture-quote-attribution`, and a valid https URL in `capture-quote-url`.
4. Click `capture-submit-btn`. Inspect modal closed, one active card, SQLite active count 1, toast `Saved quote to library.`
5. Click the new card by its accessible name. Inspect the quote stage and Inspector. Snapshot and audit.

Repeat with attribution and URL empty once if changing those branches; the save must still succeed.

## Automated coverage

- `inkling-qa run`: `capture_validation_and_sqlite_persistence` proves a valid quote save and SQLite write-through. Empty-quote validation has no dedicated automated test; use live proof when changing it.
- Static scene `demo` covers the quote card treatment with the other eight kinds.
- `inkling-qa run`: `demo_navigation_search_and_filters` exercises the Quote kind filter chip.

## Left out

No network fetch is expected for the optional source URL. It is metadata, not proof of page retrieval.
