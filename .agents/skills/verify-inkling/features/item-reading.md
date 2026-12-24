# Item-stage reading page

An item with words and no picture shows those words as a scrolling page on the item stage instead of the card's artwork. Notes render Markdown structure without its markers (headings, lists, to-dos, quotes and code), articles render their extracted text or else their summary with a `<site> · Article` line, and files render their description. The stage shows at most 4000 characters, ending mid-text on an ellipsis; a truncated note gets **Open the full note**, which reaches its editor, and a truncated article gets **Read the full article**, which reaches the reader. Status: **driven** on 2026-12-21 on Windows 11 with a real Markdown note grown past 4000 characters (truncated page, `open-full-text`, and editor route), and redriven on 2026-12-22 on Windows 11 (the same legs, plus clean-input task-list rendering on a seed note). Redriven end to end on 2026-12-24 on the Linux instabox: the item-stage reading page, truncation, and Open the full text.

## Sub-features

- `item-reading-note` a note without a picture reads as a page of its Markdown blocks on the item stage.
- `item-reading-article` an article without a picture reads its extracted text or summary, preceded by `<site> · Article`.
- `item-reading-truncate` the page stops at 4000 characters on a whole word where one is available and marks the text truncated.
- `item-reading-open-full` `open-full-text` opens the whole text in the surface that owns it: the note editor for a note, the reader for an article.

## How to get to it (user POV)

- Open a note, article or file with words and no picture. Read the page on the stage; when it ends early, choose **Open the full note** or **Read the full article**.

## Driving it through the app

Preconditions: seeded desktop run. The seed has no deterministic note over 4000 characters, so create one through the real note capture path. `$I command type` accepts up to 10000 characters, enough for the fixture.

- **Create the fixture.** `$I command addNote`, wait for `state.focus` `{textbox, Note}`, type a Markdown fixture over 4000 characters (headings, a to-do list and a quote exercise the block rendering), then `$I command press key=Enter mod=true` saves it. Prove the stored length with `$I db "SELECT id,length(body) chars FROM items WHERE body LIKE '# Field notes%'"`.
- **Open the item.** `$I command navigate to=/item/<id>`. The stage is a scrolling reading page: Markdown markers are gone, headings and list structure remain, and a leading copy of the card title is dropped. `$I snap <name>`.
- **Truncation.** When the body is over 4000 characters, `state.controls` includes `open-full-text` with label `Open the full note`. `$I snap <name>` shows the page ending in an ellipsis and the button at its end (scroll the stage if needed; the control is in `state` whether or not the accessibility tree exposes it).
- **Open the whole note.** `$I command click control=open-full-text` → `state.route` is `/item/<id>/write` and focus returns to `{textbox, Note}`. `$I snap <name>`. `$I command back` returns to `/item/<id>`.
- **Article shape.** For an article with no picture, the page's first line is `<site> · Article`; when the extracted text truncates, the button reads `Read the full article` and opens `/item/<id>/read`, the surface covered by [item-reader](./item-reader.md).

## Gotchas

- This is not the reader route. The reading page lives inside `/item/<id>` and uses the item's own words only when it has no picture or post artwork to show.
- Notes render as Markdown for display only: the markers are removed, and a horizontal rule is skipped. Plain article and file text keeps every character but collapses whitespace runs inside each line.
- The 4000-character cap counts characters after parsing starts, not the raw body's exact first 4000 in every case; assert the control and ellipsis, not a byte count.
- The item view's `edit-note` control reaches the same note editor whether or not the text truncates. `open-full-text` proves the reading page's own exit.
- Typed fixtures do not round-trip Markdown shortcuts: `type` enters the WYSIWYG editor as keystrokes, so a typed `- [x]` stays literal text and serializes escaped (`\[x\]`), and each typed blank line doubles in the stored body (every newline becomes its own paragraph). Neither is a rendering defect — seed rows written as real task lists render checkboxes with struck-through checked items (proven on `seed-note-packing` on 2026-12-22). Type the fixture for length and structure, and keep the truncation fixture well over 4000 characters of prose: 4213 stored characters of marker-heavy text parsed under the cap and showed no `open-full-text` on 2026-12-22, while 8261 mostly-prose characters did.
