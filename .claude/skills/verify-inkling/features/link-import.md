# Import links from another app

Settings > **Storage & backups** > **Other apps** > **Import from another app** reads links saved elsewhere — browser bookmarks (`.html`), Pocket, Raindrop or Instapaper exports (`.csv`), or a text file with one link per line (`.txt`) — and saves each new one as a link card at once, its page read by the ordinary background enrichment jobs. Links already in the library are skipped untouched, and entries that are not web links or are listed twice are rejected. The import can be undone afterwards, and the undo keeps any card the user has since renamed, trashed or filed in a Space. Status: **driven** on 2026-12-23 on Windows 11 through the harness's web-RPC helper and the Settings undo UI: dry-run/real report `added 2, existing 2, rejected 1`, imported metadata rows, the item view's imported Details, the `Last import` row and its confirm, and undo removing exactly the imported rows. Redriven end to end on 2026-12-24 on the Linux instabox through the web-RPC helper: dry-run counts, real Pocket rows with `import` provenance and `savedAt` dates, `last-link-import`, item Details, UI undo and the imported rows absent afterwards.

## Sub-features

- `link-import-choose` the row's **Choose file…** (`import-links`) opens the native file picker; a recognizable export dropped on the library imports its links instead of saving the file. `.txt` URL lists import only from Settings, never by drop.
- `link-import-confirm` before anything is saved the app's own confirm shows `<n> links from <source>[, <m> already in your library]`, explains that cards appear at once and pages are read in the background — plus whether tags, folders and notes come along — and asks with confirmLabel `Import <n> links`.
- `link-import-rows` each new link becomes a link item with `captureSource` `import` in its metadata, `created_at` set to the export's own saved-at time, and an `imported` metadata object `{from, batch, at, tags, folder, note}`. Existing library links stay exactly as they are.
- `link-import-details` the item view of an imported link shows Details rows **Imported from** (the source name), **Folder** (` › `-joined) and **Tags** — each tag a button that runs a library search for it and closes the item — and an **Imported note** section when the export carried one.
- `link-import-undo` the import toast carries **Undo**; later, the Settings **Last import** row (`<from> · <date> · <n> links`) offers **Undo import** (`undo-link-import`) while any of its links remain removable. Its confirm asks `Remove <n> imported links?` — detail `Only the cards this import added are removed. Nothing else in your library changes.`, or `The <m> you've renamed, archived or added to a Space since stay in your library.` — with confirmLabel `Remove`. Undo deletes the import's untouched rows and reports kept ones in the `Import undone` toast; when nothing remains that undo can take back, the row disappears.

## How to get to it (user POV)

- Open **Settings**, **Storage & backups**, and under **Other apps** choose **Import from another app** → **Choose file…**, or drop the export file on the library. Read the summary, confirm, and the cards land in Everything at once.

## Driving it through the app

The file picker is native and unreachable, so the programmatic path is the app's own `importLinks`/`lastLinkImport`/`undoLinkImport` RPCs, driven through the paired loopback web access host by the harness helper:

```sh
bun .claude/skills/verify-inkling/scripts/library-rpc.ts import-links <input.json>      # runs one import, prints the report
bun .claude/skills/verify-inkling/scripts/library-rpc.ts last-link-import             # prints the LastLinkImport or null
bun .claude/skills/verify-inkling/scripts/library-rpc.ts undo-link-import <batch>     # undo without the UI
```

Preconditions: seeded desktop run with **Web access turned on** (the helper pairs over loopback like a browser; see [web-access](./web-access.md)). The input file is the `ImportLinksInput` shape: `{"from": "Pocket", "links": [{"url": "https://…", "title": "…", "savedAt": 1700000000000, "tags": ["…"], "folder": ["…"], "note": "…"}]}`, with `"dryRun": true` for the confirm-counts preview. For links the library already holds, point some at the same URLs as existing rows (the seeded `capture-link` pass rows, or a URL you capture first) and include one entry that is not a web link, to exercise all three report counts.

- **Dry run.** `import-links` with `dryRun: true` saves nothing and prints `{"added": 2, "existing": 2, "rejected": 1}`-style counts; `db` item count unchanged.
- **Real import.** The same file without `dryRun` prints the report with a `batch` id. `$I db "SELECT title, json_extract(metadata,'\$.captureSource') cs, json_extract(metadata,'\$.imported.from') ifrom, json_extract(metadata,'\$.imported.batch') batch, created_at FROM items WHERE json_extract(metadata,'\$.captureSource')='import'"` → the new rows with `cs` `import`, the `from` you sent, one shared batch id, and `created_at` equal to the link's `savedAt`. `$I snap <name>` once the cards render.
- **Details.** `$I command navigate to=/item/<imported id>`; `$I snap <name>` shows Details rows Saved, From, Imported from, Folder (` › `-joined) and the tag buttons. Clicking a tag button runs a library search for the tag and closes the item (proven 2026-12-23).
- **Last import.** `last-link-import` prints `{batch, from, importedAt, count, kept}` — count is what undo can still remove. In Settings the row shows `<from> · <date> · <n> links` and `undo-link-import`.
- **Undo through the UI.** `openSettings` → `settings-library` → `click control=undo-link-import` → `state.confirm` reads `Remove <n> imported links?` with the detail above and confirmLabel `Remove`. `answer confirm=true` → the rows are gone from `db`, `last-link-import` prints `null`, and the toast reads `Import undone`. `$I snap <name>` of the confirm before answering.
- **Kept links.** Rename, trash or file one imported card before undo and it survives (`kept` counts it); its `imported` metadata stays but undo no longer targets it.

## Gotchas

- `importLinks` never touches the network: cards appear at once and the pages are read by ordinary enrichment jobs afterwards, through the same lanes as any capture.
- `imported.from` is capped at 60 characters and each tag/folder label at 100, at most 30 labels; `batch` groups one call's rows.
- The `importedAt` clock is the library's, not the export's: `savedAt` becomes `created_at`, but the undo row's date is when the import ran.
- A URL already in the library — even in the Trash — counts as `existing`, not `added`, and so does a repeat inside the file itself (the first occurrence is the one kept); `rejected` is only for entries that are not web links at all.
- `undoLinkImport` is not a time machine: it removes exactly the rows the batch added that are still untouched, so a second undo of the same batch removes nothing and the Last import row goes away.
- `import-links` "Choose file…" opens the native picker, which this driver cannot reach — verified-unreachable, as with every native picker; the drop path is OS input for the same reason. The RPC path above is the same call the UI makes after the file is read, minus only the parsing of the export format.
