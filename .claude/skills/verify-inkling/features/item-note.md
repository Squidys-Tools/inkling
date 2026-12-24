# An item's own note

Every item that is not itself a note carries a **Note** field on its item view (`item/NoteField.tsx`, control `item-note`): the user's own words about the thing, saved as typed — after an 800 ms pause, on blur, and when the item closes — stored verbatim in `items.note` and indexed for search (schema v15). A note item has no such field: its words are its body, edited in [the write page](./edit-note.md). Nothing else writes the column, and the field never rewrites a user's text. Status: **driven** on 2026-12-23 on Windows 11 (field focused on a quote, text saved and read back in `items.note`). Redriven end to end on 2026-12-24 on the Linux instabox: the item note saved exactly, round-tripped in the UI, and was found by search.

## Sub-features

- `item-note-save` typing saves automatically: after an 800 ms idle pause, when the field blurs, and when the item view closes mid-pause — nothing is lost.
- `item-note-search` the note is indexed for library search, so words only in the note find the item.
- `item-note-clear` emptying the field stores an empty note (the RPC takes `""` as clearing).
- `item-note-quiet` the library stores the words verbatim; AI never rewrites them (product rule: quiet intelligence).

## How to get to it (user POV)

- Open any saved link, image, screenshot, PDF, quote, video or file and write in **Note** (placeholder `Add a note…`). No save button — it keeps what you write as you write it.

## Driving it through the app

Preconditions: seeded library. Pick any active item that is not itself a note — the recipe below uses the seeded article `preview-article`. (In a combined pass the quote captured for [capture-quote](./capture-quote.md) works too; it was what the 2026-12-23 drive used.)

- **Write.** `$I command navigate to=/item/preview-article`, `$I command click control=item-note` puts focus in the field, then `$I command type 'text=verify own note probe'`. The textarea is uncontrolled, so read the proof from the database, not the DOM.
- **Settle.** The save lands after an 800 ms pause, or force it by blurring — `press key=Escape` blurs the field (the first Escape leaves the note, the next closes the item). Poll `$I db "SELECT note FROM items WHERE id='preview-article'"` until it reads `verify own note probe` — never a fixed sleep.
- **Search.** Once the row carries it, `$I command search` plus `type 'text=probe'` finds the item by the note's own words (after the index write settles). `$I snap <name>`.
- **Clear.** Select all in the field (`press key=a mod=true`) and delete; after the pause `note` reads empty.

## Gotchas

- The control is a `<textarea>`: `click` only focuses it; the text goes in through `type` as real input. There is no Save control to click — asserting on the database row is the whole proof.
- `items.note` exists on every row since schema v14, but only non-note kinds render the field.
- An in-flight save failing (offline library error) re-marks the draft dirty and retries on the next change; a read-back landing mid-typing never moves the caret, by design of the uncontrolled field.
- The note is indexed for search but is not the item's `description`: it never appears on the card, only on the item view and in search's index.
