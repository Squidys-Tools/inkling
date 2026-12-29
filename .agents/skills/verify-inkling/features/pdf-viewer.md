# PDF viewer: removed

The old in-app PDF viewer no longer exists in the native Rust/Rune app. PDF items are document cards backed by saved files. Their extracted or OCR text appears in the Inspector when present, and Show in folder is an operating-system action captured by source-action tests.

Use:

- [Item text in the Inspector](./item-reading.md) for extracted PDF text.
- [Item detail](./item-detail.md) for source actions and file opening.
- [Library cards](./library-cards.md) for the PDF card treatment.

Do not use recipes or assertions from the retired Electron PDF viewer.
