# Capture files, paste, and drop

The library accepts local files through Choose files, paste, and drag-and-drop. Files keep their bytes under `assets/items/<id>/`, are classified by kind, and become cards immediately. Paste treats copied files as files, a copied image as an image, a URL-like string as a web link, and other text as a note. Paste does nothing while a modal or text field owns the clipboard. Files saved over an open regular Pile are filed there.

## User path

- Capture, then `capture-files-btn`, choose one or more files in the OS picker.
- Copy a file, image, link, or text and press Ctrl/Cmd+V on the library grid.
- Drop files onto the grid.

## Prove it live

Free-form MCP cannot inject clipboard files or resolve a native picker. Prove the visible entry points, then use the Rust tests for transport.

1. In fixture `empty`, open Capture and inspect `capture-files-btn` and `capture-screenshot-btn`.
2. Audit the modal and snapshot it.
3. Close it with `capture-cancel-btn` and inspect that no item was created.
4. If changing paste behavior, run `cargo test -p inkling-qa --test paste` and record its result.
5. If changing file saving, kind detection, or active-Pile membership, run the host tests below and record them.

## Automated coverage

- `cargo test -p inkling-qa --test paste`: paste shortcut asks the OS clipboard, saves links, dedupes to the existing item, and does not save while a modal is open. Text-field ownership depends on host event routing and has no dedicated current test; say so when changing it.
- `cargo test -p inkling-app --test choose_files`: Choose files opens a multiple-file picker, closes Capture, and surfaces the no-library error in that isolated Runtime test. It does not prove a successful SQLite save; use the host file-drop test for save behavior.
- `cargo test -p inkling-app host::tests::a_dropped_file_becomes_a_card_of_its_kind`: dropped files become the right card kinds.
- `cargo test -p inkling-app host::tests` also covers pasted images/text and active-Pile file membership in the file-drop test body.
- `cargo test -p inkling-jobs --test capture`: byte copying, kind classification, asset naming, thumbnail protection, OCR indexing, and repair of older file-notes.
- `cargo test -p inkling-jobs --test duplicates`: content dedupe and restoring an archived duplicate. Empty and oversize guards have no dedicated current integration test; say so when changing them.

## Left out

Real OS clipboard byte formats, OS drag-out/drop transport, file picker behavior, antivirus interference, and shell integration are machine-level. Do not use the person's real clipboard or files to prove them.
