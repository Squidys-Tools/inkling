# Capture by deep link

The app's `inkling://capture?url=...` intake saves the URL as a card at once, then enriches it in the background, like a link typed into the add tile. Status: **driven** on 2026-11-19 (run `mwn9snd7-aebf`), as a launch argument, and redriven on 2026-12-21 on Windows 11 (`https://example.com/` became the `Example Domain` card with `captureSource` `browser extension`). Not driven: the OS-level handler (a browser or the shell opening `inkling://`), which only a packaged build registers. Redriven end to end on 2026-12-24 on the Linux instabox in fresh seeded run `my1eojax-5715`: the launch argument became the first card, titled `Example Domain`, kind `url`, `captureSource` `browser extension`.

## Sub-features

- `deeplink-launch` a `inkling://capture?url=...` argument at launch saves the URL as a card.
- `deeplink-enrich` the background job replaces the domain title with the page's.
- `deeplink-repeat` a link whose page the library already has saves nothing and opens the existing item's view instead (`#/item/<id>`, an archived match is restored) — the same `captureUrl` dedupe [capture-link](./capture-link.md) proves through the add tile and [capture-extension](./capture-extension.md) through the receiver; the skill has no route to hand a second link to a running app, so this leg is verified at that shared intake, not re-driven here.

## How to get to it (user POV)

- Another app or a browser opens `inkling://capture?url=...`. In a verification run the same link is given to `launch`.

## Driving it through the app

Preconditions: the machine can reach the URL. The app opens on `/`, where `state.cards` can show the new card.

- `$I launch --link "inkling://capture?url=https://example.com/"`. The launcher accepts only a plain `inkling://capture?url=...` value and passes it to Electron as an argument; `main.ts` hands the arguments to the capture intake at startup.
- **Proof.** `$I db "SELECT id,kind,title,source_url,metadata FROM items ORDER BY created_at DESC LIMIT 1"` → kind `url`, source_url `https://example.com/`, metadata `captureSource` `browser extension` (the label outside url and quote captures get; a saved image row writes none — though a failed image download falls back to a `url` row of the page URL, not the image URL, that does carry it). The title starts as `example.com` and becomes `Example Domain`; on a warm machine enrichment finishes before the first query, so poll until `Example Domain` and do not require seeing the domain title. Enrichment can rewrite `source_url` to the page's canonical URL — `example.com` is canonical to itself, but for a URL that redirects, assert `kind`/`title`/`captureSource`, not the posted `source_url`.
- `$I state` lists the new row's `id` first in `cards` (the capture does not navigate, so stay on `/` with no page over the grid), and `$I snap <name>` shows its card `Example Domain`.

## Gotchas

- The app also parses quote (`&selection=` with `&title=` as attribution) and image (`&image=&alt=`) links (`apps/desktop/src/capture/deep-link.ts`), but `launch --link` only accepts the plain `?url=` form, so those are not driven. A link that does not parse is ignored.
- Dedupe happens inside `captureUrl`: a repeat finds the row by `url_key` (the launch-arg intake runs before the window exists, so the open lands on `pendingOpen` and navigates once the window is ready) and an archived-only match is un-archived (`items.ts`). Either way `items` gains no row; a restore raises `Everything` by 1, as the Trash's Restore does, so check `items` before reading a higher count as a new save.
- Only at `launch` for the harness: a running app does take links — `second-instance` argv and macOS `open-url` feed the same intake and raise the window (`main.ts`) — but this skill has no route to hand one, and `launch` refuses while a run is live.
- The app's parser also accepts `&title=` (pins the title through enrichment — `preserveTitle` in `pendingUrlCapture` keeps the article title from replacing it), `&selection=` (saves a quote) and `&image=&alt=` (saves an image), all under `inkling://capture`; the launcher's `SAFE_LINK` admits only the plain `?url=` form with a raw unencoded http(s) value (its class excludes `%`, `&`, `?` and `#` — a target carrying its own query or fragment is refused), and it can still admit values the app drops silently (empty `url`, a non-http(s) scheme, or a private-network host — `deep-link.ts` runs `publicWebUrl` on the value, unlike the add tile which saves private URLs and lets `enrich_url` fail). An invalid `&image=` drops the whole link, `inkling://CAPTURE` is refused (case-sensitive), and the first `url` parameter wins. Deep-link and receiver url/quote captures write `metadata.captureSource` `browser extension`, not `add tile`; image captures write none.
- The OS handler is registered only in packaged builds (`apps/desktop/src/capture/outside-captures.ts`), so an unpackaged run never takes `inkling://` from the installed app. Do not add a packaged run to this skill: it opens the user's real library.
- Offline, the card keeps the domain title and the enrichment job fails or retries: check `jobs.status`.
