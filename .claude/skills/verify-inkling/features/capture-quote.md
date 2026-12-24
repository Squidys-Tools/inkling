# Capture a quote

Capture a quote saves quote text with an optional attribution as a quote card. Status: **driven** on 2026-11-19 (the redesigned page: `New quote` heading, multiline quote text, dirty status line), and again on 2026-12-14 on the Linux instabox including repeat, archived-restore and the content fingerprint. Redriven end to end on 2026-12-24 on the Linux instabox: Add > Quote saved quote text and attribution verbatim with a fingerprint, exact and archived repeats kept one row, and no repeat queued another embedding job.

## Sub-features

- `quote-open` opens the quote form from Add.
- `quote-save` saves the quote and shows its card in Everything.
- `quote-store` stores title, attribution and source label.
- `quote-repeat` saving the same trimmed quote text for the same normalized source URL resolves the existing row instead of duplicating it; an archived repeat is restored.

## How to get to it (user POV)

- Choose **Add**, then **Quote**, or press Ctrl+Shift+N.

## Driving it through the app

Preconditions: seeded library, on `/`; leave `Source URL` empty to stay offline.

- **Open.** `$I command addQuote` (Ctrl+Shift+N), or the `Add` menu's `Quote` (`click control=add`, then `click control=add-quote`), then read `state` until route is `/add/quote` and focus `{textbox, Quote text}`. The page has a multiline `Quote text` field plus `Attribution` and `Source URL`, and a `Back` button. Once any field has text the status line reads `New quote` · `Ctrl ↵ saves · Esc discards`, and `Discard`/`Save to library` appear; Save stays disabled until quote text is set. The `Add` menu's `Quote` opens the same page through agent-desktop (capture-note.md).
- **Fill.** `$I command type 'text=Small steps cross oceans'`, `$I command press key=Tab` (focus moves to `Attribution`), `$I command type 'text=Ada Probe, Notes'`. `$I snap q1`.
- **Save.** `$I command press key=Enter mod=true` from any field (plain Enter from `Attribution` or `Source URL`).
- **Discard.** An alternative to Save, in its own pass (a save clears the draft): `$I command press key=Escape` with text opens the confirm `Discard this quote?` (`confirmLabel` `Discard`); `$I command answer confirm=true` empties the fields and stays, `false` keeps the draft. Escape on an empty page goes back.
- **Proof.** Saving steps back to the view you came from. `state.cards` gains the new id; `$I snap q2`; `$I db "SELECT kind,title,description,body,source_label,metadata,length(content_fingerprint) fp FROM items ORDER BY created_at DESC LIMIT 1"` → kind `quote`, title = the quote, description = `Ada Probe, Notes`, body `''`, source_label `Ada Probe`, metadata `captureSource` `quick quote` plus `attribution`, `quoteText` (indexed for search) and `text`, fp `64`. Driven through the app on the Linux box on 2026-12-05 and again on 2026-12-14.
- **Repeat.** Save the same quote text and attribution again. The app opens the existing item in the form's place, toasts include `Already in your library`, the count of rows whose metadata `quoteText` matches stays 1, and no second `generate_embedding` job is queued. Quote identity is the trimmed quote text plus the normalized source URL; with `Source URL` empty, a different attribution still repeats the same row. Archiving that quote and saving it again restores it (`archived` back to `0`).

## Gotchas

- Unlike the note editor, the fields are plain textfields. An unsubmitted quote draft persists for the session: `Back` or the sidebar keeps it, and reopening the page restores it.
- The page's `Discard` button opens the same `Discard this quote?` dialog rather than clearing immediately. A bad `Source URL` is refused client-side (`for the source, enter a web address, such as example.com.`), a bare domain gains `https://`, and a refused save keeps the draft while the status line reports `Couldn’t save this yet: <msg>` (curly `’`) as `role="alert"`. Saving while a Regular Space is shown files the quote into it, and a successful save posts a `Saved to your library` toast. Match the status line loosely — its `New quote` and the keys are separate nodes, so the accessible text joins them with no `·` between.
- A filled `Source URL` never fetches: quotes only queue `generate_embedding`. It does change the row — `source_url` set, `source_label` becomes the URL's hostname instead of the comma split, `metadata.sourceUrl` added. Leave it empty for a deterministic `source_label`.
- Attribution is stored whole in `description`; `source_label` is the part before the first comma when no `Source URL` is given (null when attribution is also empty). The form and library cap quote text at 2000 UTF-16 units and attribution at 240. For identity, the quote body is trimmed and a present source URL must normalize to HTTP(S) with a host; normalization canonicalizes the URL and drops its fragment. Attribution is not part of identity.
