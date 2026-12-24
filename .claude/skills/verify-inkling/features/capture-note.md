# Capture a note

Capture a note saves typed text as a note card in Everything immediately, with a stored `note` row. Status: **driven** on 2026-11-19 (menu click path, Ctrl+Enter save), on 2026-12-04 through the app's API, and again on 2026-12-14 on the Linux instabox including exact-body repeat, archived-restore and the content fingerprint. Redriven end to end on 2026-12-24 on the Linux instabox: Add > Note saved through Ctrl+Enter, its row and fingerprint matched the typed text, exact and archived repeats kept one row, and no repeat queued another embedding job.

## Sub-features

- `note-open` opens the note editor from the Add menu.
- `note-save` saves the text and steps back to the view under the editor (usually Everything) with a new card.
- `note-store` persists the body in the library.
- `note-repeat` saving exactly the same note body resolves the existing row instead of duplicating it; an archived repeat is restored.

## How to get to it (user POV)

- Choose **Add** in the top bar, then **Note**. The `n` / Ctrl+N shortcut opens the same editor. Ctrl+Enter also saves.
- Paste, drag and drop, and the extension create other kinds; not this feature — except text: pasted or dropped plain text while the library grid is shown creates a `note` row straight to the library with no editor (`captureSource` `clipboard` / `drag and drop`; a URL alone becomes a `url` item instead). Non-URL text entered in the grid's `Add a note or a link` tile saves a `note` row the same way, `captureSource` `add tile` — the tile's URL branch is [capture-link](./capture-link.md).

## Driving it through the app

Preconditions: seeded library, `doctor` all PASS, sidebar reads `Everything 99`.

- **Before.** `$I snap 01-before`; `$I db "SELECT count(*) FROM items WHERE archived=0"` → 99.
- **Open the editor.** `$I command addNote`, then read `state` until route is `/add/note` and focus `{textbox, Note}` (text typed before that is lost). The editor shows no save or close control while empty; once dirty, `Discard` and `Save to library` appear beside an `Edited` status.
- **Enter text.** `$I command type 'text=verify probe alpha'`; `$I snap 02-typed`.
- **Save.** `$I command press key=Enter mod=true` (Ctrl+Enter, Cmd+Enter on macOS) → route back to `/`, toasts include `Saved to your library`.
- **Proof.** `$I snap 03-saved`; `$I db "SELECT kind,title,body,body_format,archived,metadata,length(content_fingerprint) fp FROM items ORDER BY created_at DESC LIMIT 1"` returns kind `note`, title `null`, body `verify probe alpha`, body_format `md`, archived `0`, metadata `{"captureSource":"quick note"}`, fp `64`; a `generate_embedding` job is queued for it. Driven on the Linux box on 2026-12-04 and again on 2026-12-14.
- **Repeat.** Open the note editor again, type exactly `verify probe alpha`, and save. The app opens the existing item in the editor's place, toasts include `Already in your library`, the count of rows with that body stays 1, and no second `generate_embedding` job is queued. Archiving that note and saving the same body again restores it (`archived` back to `0`) instead of creating another row. Note dedupe compares the exact markdown body, including leading and trailing whitespace; a note's title is not part of its identity.
- **The Add menu path.** `$I command click control=add` opens the `Add` menu (it opens on mousedown, which `click` sends first); `state.controls` then lists `add-note`, `add-quote`, `add-file` and `add-screenshot`, and `click control=add-note` opens the same editor. The menu is Base UI's, not `showContextMenu`, so `state.menu` stays null and `choose` does not apply. Driven with `add-quote` on the Linux box on 2026-12-05.

## Gotchas

- A fresh quick note stores a null title; the card is `Note: <title>` after a rename, and without a title `Note: Untitled note`. Don't search the grid for the body text.
- The `Everything` count includes only active items; the seed also has archived rows.
- Empty text is refused; text that is only a URL is saved as a `url` item (an `Article:` card — a recognized YouTube/Vimeo link renders `Video:`), not a note.
- A draft restored into the editor (leaving `/add/note` and coming back) opens already dirty: `Discard`/`Save to library` are visible at once, not only after typing. The `Format selection` bubble also stays up while its link field is open, not only while text is selected.
- Every save posts a `Saved to your library` toast whose description is the card title; Escape on a dirty note asks `Discard your changes to this note?` in an `alertdialog` (`Cancel`/`Discard`), while `Back` leaves without asking and keeps the draft. Saving while a Regular Space is shown files the note into it (`space_items` gains a row — the card is not only in Everything).
- In the web preview `createNote` titles the note from the body's first line (`Note: verify probe alpha`, not `Note: Untitled note`) and queues no `generate_embedding` job — the null-title and job proofs are full-app only. The preview repeats the same dedupe shape (exact body, archived repeats restored), but its fingerprint rows are not real SQLite rows.
- After ONE fresh capture there are two `Note: Untitled note` cards — the seed already carries an untitled note (`seed-note-landlord`, title `""`). The harness backfills seed note/quote fingerprints before launch, so a repeat of a seeded note is deduped like a real migrated row; use the capture you made as the fingerprint proof either way. A repeat of your capture must not add a third card. Find the new one by body in `db`, not by card name.
