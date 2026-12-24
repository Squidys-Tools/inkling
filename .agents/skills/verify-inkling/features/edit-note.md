# Edit a note

Edit note reopens a saved note's body in the full-page editor and saves the change in place. Status: **driven** on 2026-11-19 with agent-desktop (note card opens the item view; `Edit note` reaches the write page; saving stays on the write page) and on 2026-12-04 through the app's API. Redriven end to end on 2026-12-24 on the Linux instabox: the item view's Edit note page saved the replacement body in place with database proof.

## Sub-features

- `edit-open` opens the editor with the existing body.
- `edit-save` replaces the body in place; `Back`/`Details` then returns to the item view.
- `edit-store` updates `body` and `description`, keeps `title` and `created_at`, bumps `updated_at`, and re-enqueues `generate_embedding` on the body change.

## How to get to it (user POV)

- Open a note card — it lands on the item view; choose **Edit note** there to reach the write page.
- Leaving with unsaved edits (`Back`, `Details`, Escape, other navigation) asks "Discard your changes to this note?" through the shared confirm (`Cancel`/`Discard`; not driven). Inside the editor, Escape on a dirty buffer asks to revert in place.

## Driving it through the app

Preconditions: a note with body `verify probe alpha` exists (run capture-note first). Read its id with `$I db "SELECT id FROM items WHERE body='verify probe alpha'"`.

- **Open the note.** `$I command navigate to=/item/<id>` lands on the item view (`Edit note`, `Add to Space`, `Move to Trash`; `Add to Space` renders only while a Regular Space exists); `$I snap 04-open`.
- **Open the editor.** `$I command click control=edit-note`, or `$I command navigate to=/item/<id>/write` (what `Edit note` does), → focus `{textbox, Note}` holding `verify probe alpha`; `Back` and `Details` only — `Discard`/`Save` render only while dirty.
- **Replace the body.** Once `state` shows that focus, `$I command press key=a mod=true` (select-all is proven on Linux only), then `$I command type 'text=verify probe edited'`; `Discard`/`Save` appear with the `Edited` status. `$I snap 05-typed`.
- **Save.** `$I command press key=Enter mod=true`. Saving does not navigate: the route stays `/item/<id>/write` and `Discard`/`Save` disappear. `$I command back` returns to the item view.
- **Proof.** `$I snap 06-saved`; `$I db "SELECT title,body,description,created_at,updated_at FROM items WHERE id='<id>'"` returns body and description `verify probe edited`, title `null`, `created_at` unchanged, `updated_at` later. Driven on the Linux box on 2026-12-04.

## Gotchas

- Address the note by id, never by card name: after ONE untitled capture there are already two `Note: Untitled note` cards (the seed carries `seed-note-landlord`).
- The editor is a full-page route, not a dialog; the Save button's name is `Save` — `Save to library` exists only on the add forms (the new-note and new-quote pages), never on the write page.
- The editable field is a contenteditable body: `press key=a mod=true` selects all of it, and `type` replaces the selection.
- A stored body whose first LINE equals the item's title opens in the editor without it and gets it re-attached on save (`notes.ts`) — `textfield Note`'s value is the rest of the body only, while `description` still derives from the full stored body.
- The `Edited` status's accessible text joins its pieces without a space — `EditedCtrl ↵ saves · Esc discards` — match `Edited` as a prefix or use `--contains`. Undoing every edit re-hides `Discard`/`Save` (the dirty check compares against the opening or, after a save, the last-saved body); while a save is in flight the button reads `Saving…` disabled and page Escape/`Back` is swallowed.
