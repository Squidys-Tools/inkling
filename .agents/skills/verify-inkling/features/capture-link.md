# Capture a link

Capture a link saves a URL as a card at once, then fills in title and description in the background. Status: **driven** on 2026-11-19. Like the deep-link and receiver captures it fetches the URL (network); this is the networked capture driven through the add tile. Redriven end to end on 2026-12-24 on the Linux instabox: the typed URL card appeared instantly, enrichment filled its title, the exact repeat opened the existing item with `Already in your library`, an archived repeat restored it, and a changed query saved a second copy.

## Sub-features

- `link-instant` the card appears immediately with the domain as its title.
- `link-enrich` a background job fills title and description from the page — the title only while it still equals the capture-time domain placeholder (a title you set or renamed is kept), the description only while empty.
- `link-repeat` a URL the library already has (same page after dropping scheme, default port, trailing slash, fragment and `utm_*`/`fbclid`-style parameters) saves nothing: `Everything` keeps its count, the existing item's view opens (`#/item/<id>`) and an "Already in your library" toast shows. An archived match counts too and is restored (archived flips back to 0), still with no new row. Proof: `db "SELECT COUNT(*) FROM items WHERE url_key = 'example.com'"` stays 1. Driven 2026-11-29 on the Linux box; the archived-restore leg driven 2026-11-30 on Windows.

## How to get to it (user POV)

- On Everything, type or paste the URL into the add tile (the grid's first cell) and press Enter. There is no Add > Link: the tile replaced it. Paste straight onto the grid captures the URL too (drag and drop is not driven). The deep link and the extension receiver are [capture-deep-link](./capture-deep-link.md) and [capture-extension](./capture-extension.md).

## Driving it with agent-desktop

Preconditions: seeded library; the machine can reach `https://example.com/`.

- **Fill and save.** On Everything, `$I ad set-value "$($I ref textbox 'Add a note or a link')" 'https://example.com/?verify-tile'`, then `$I command press key=Enter`. The tile empties. On Windows `ad press return --window-id '{window}'` is refused when the window does not already own OS focus (`STALE_REF` / `exact_window_focus_unconfirmed`); the command press is real Chromium input into the field `set-value` focused.
- **Instant proof.** `$I tree | grep -E 'Everything|Article:'` shows `Everything` +1 and group `Article: example.com`; `db "SELECT kind,title,source_url,source_label,json_extract(metadata,'$.captureSource') cs FROM items ORDER BY created_at DESC LIMIT 1"` → kind `url`, title `example.com`, source_url `https://example.com/?verify-tile`, cs `add tile`.
- **Enrichment proof.** Re-run the same `db` query until `title` is `Example Domain` (about 5 s); `db "SELECT kind,status,error_message FROM jobs WHERE item_id='<new id>' ORDER BY created_at"` lists an `enrich_url` job `completed`. Poll the query; do not assume a fixed delay. Driven end to end on Windows on 2026-12-12.

## Gotchas

- The query parameter in `https://example.com/?verify-tile` keeps this recipe distinct from the deep-link feature's root `https://example.com/` capture when both run in one maintenance pass; unknown parameters remain in `url_key`, and example.com serves the same page. Driven with successful enrichment on Windows on 2026-12-12.
- Grid paste is reachable without `--headed`: with focus outside an editable field, `$I ad clipboard-set 'https://example.net/'` then `$I command press key=v mod=true` pastes as real Chromium input; the window's paste handler saves it with `captureSource` `clipboard` (proven on Windows on 2026-12-12). Inside the add tile the same paste fills the tile instead, because the window handler skips editable targets.
- The card is named `Article: <title>` for an ordinary page and its title changes after enrichment, so re-resolve it by the current title. A saved video-provider URL (YouTube or Vimeo — the only mapped providers) becomes a `Video:` card instead, and an x.com or twitter.com status URL can display as `Post:` — don't substitute one into the recipe. A bare domain typed into the tile saves as `https://<domain>/` (`withScheme` adds the scheme before `captureUrl`).
- Enrichment can rewrite `source_url`, `source_label` and `metadata.sourceUrl` to the page's canonical URL — on a redirecting URL assert `kind`/`title`/`captureSource`, not the posted `source_url`. A private-network URL saves (no public check on this path) but `enrich_url` fails permanently on it — the stored `error_message` is the human text (`Private network URLs are not supported.`), not the `invalid-url` code. Permanent errors (`invalid-url`, `content-too-large`, 4xx other than 408/429) never retry; only transient failures get the three retries (10 s/30 s/90 s) before `failed`. In the web preview `captureUrl` ignores `captureSource` and strips `www.` from `source_label` — the metadata assertion is full-app only.
- Offline, the card keeps the domain title (partial result) and the job fails or retries: check `jobs.status`.
- A repeated save of the same page opens the existing item instead of saving (`link-repeat`); a match in the Trash is restored from it rather than duplicated (its `archived` flips back to 0 — no new row either way).
- A link capture queues exactly one job, `enrich_url`; `generate_embedding` is chained after enrichment succeeds — and for a qualifying x.com or twitter.com status URL whose post references media it has no local copy of yet a silent `x_post_media` job too. Two more silent kinds can follow enrichment: `article_images` (a non-post, non-book page with html or imageUrls — it keeps the page's pictures offline) and `book_cover` (a book page with no thumbnail). Enrichment can also rewrite the stored kind to `'book'` when the extractor identifies a book page, while a video link's row stays `kind='url'` even when the card displays as `Video:` (the card kind is display-derived). Links never get a poster job (`video_poster` is for saved video files only). Wait on the specific `enrich_url` row.
