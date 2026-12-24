# Capture through the inbox

A capture intent left in `<library>/inbox/`, which earlier versions of the capture companion wrote, is imported whether inkling is closed or already running. Inkling validates the envelope and payload again, imports valid captures in filename order, deletes each file only after its save completes, moves invalid or exhausted files to `inbox/rejected/`, and surfaces one failed-capture toast for a rejection. Status: **driven** on 2026-12-14 on the Linux instabox (startup import, running `--import-inbox` import, repeat convergence, malformed and oversized rejection, valid page/quote/note fixtures, image-download fallback, and invalid-name ignore), again on 2026-12-15 on Windows 11, the startup/running/malformed/oversized/invalid-name legs again on 2026-12-17 on Windows 11, the startup/running/rejection/fixture-matrix legs again on 2026-12-18 on Windows 11, and the startup/running legs with provenance and fingerprints again on 2026-12-21 on Windows 11. This file covers inbox import; the background service that reads it is in [keep-running](./keep-running.md). Redriven end to end on 2026-12-24 on the Linux instabox: the running second-instance handoff and the accepted/rejected fixture matrix in run `my1aj1jz-bfc4`, then a fresh `launch --inbox` startup import in run `my1eronn-c604` left inbox and rejected empty.

## Sub-features

- `inbox-startup` a capture already in `<library>/inbox/` imports when the app starts.
- `inbox-running` a second instance handed `--import-inbox` makes the running single instance import new files without opening, raising or focusing a window.
- `inbox-background` a first instance whose only intent is `--import-inbox` opens no main window, finishes the inbox and queued work, then exits; a normal launch, capture deep link or macOS activation makes the run foreground permanently before automatic quit starts, and is honored by a foreground replacement process when it arrives during that quit.
- `inbox-provenance` the envelope's `source` becomes the saved row's `metadata.captureSource` instead of the receiver's default `browser extension`.
- `inbox-repeat` a repeated note or quote resolves to the existing row, restores it when archived, deletes the inbox file anyway, and opens the existing item.
- `inbox-reject` malformed or unsaveable files move to `inbox/rejected/` and report one failure; files that cannot be moved safely stay in the inbox for a later pass.

## How to get to it (user POV)

- A writer creates `<library>/inbox/<64 lowercase hex>.json` atomically. The envelope is `CaptureIntentV1`: `version: 1`, an ISO `receivedAt`, a non-empty provenance `source`, and a capture payload. Page, quote, image and note payloads use the same strict validation as the extension receiver; only notes have no URL.
- When inkling is closed, its next startup scans the inbox. A startup whose only intent is `--import-inbox` is windowless: it imports, waits for the persisted job queue (including silent media work) to become inactive, and quits. With keep running on, it leaves the service to do that and quits at once. When inkling is running, another copy started with `--import-inbox` reaches it through Electron's single-instance handoff, which scans asynchronously without opening or disturbing a window. A normal launch, a capture deep link or macOS activation is user-visible intent: before automatic quit starts it shows the main window and cancels the background run's automatic quit permanently. After that quit starts, the handoff is deferred into one replacement process: foreground intent wins and carries capture deep links, while import-only intent relaunches as background `--import-inbox`.
- Names that are not exactly lowercase 64-hex `.json` are ignored, not rejected. Symlinks and non-regular files are never trusted. Rejected files purge after 30 days.

## Driving it through the app

Preconditions: a seeded desktop run. For startup coverage use a fresh launch; for running coverage use the run already up.

- **Startup.** Launch with `$I launch --inbox 'inbox startup <marker>'`. The harness writes a note intent whose source is `companion startup verify` before Electron starts; the app's ordinary startup scan imports it.
- **Startup proof.** `$I db "SELECT kind,title,body,json_extract(metadata,'$.captureSource') cs,length(content_fingerprint) fp FROM items WHERE body='inbox startup <marker>'"` → kind `note`, title `null`, cs `companion startup verify`, fp `64`. `$I inbox-files` → both `inbox` and `rejected` empty. `$I snap <name>` shows the new card and Everything at 100.
- **Running.** `$I drop-inbox note 'inbox running <marker>' 'companion running verify'`, then `$I import-inbox`. The second instance exits 0 after the handoff; the first instance imports asynchronously, so poll rather than assuming a delay.
- **Running proof.** Poll `$I db "SELECT kind,body,json_extract(metadata,'$.captureSource') cs,length(content_fingerprint) fp FROM items WHERE body='inbox running <marker>'"` for the note row with cs `companion running verify` and fp `64`, and `$I inbox-files` until `inbox` is empty. `$I snap <name>`.
- **Rejection.** `$I drop-inbox fixture eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee.json`, then `$I import-inbox`. The malformed fixture leaves `inbox`, appears in `rejected`, and `state.toasts` includes `Couldn’t save this yet` once. The oversized `ffffffff…json` fixture is refused by the size check before any save attempt and also moves to `rejected`.
- **Fixture matrix.** The valid `aaaaaaaa…json` page and `dddddddd…json` note import as rows, with the note's whitespace preserved exactly; `bbbbbbbb…json` imports a quote with a 64-character content fingerprint. In the 2026-12-14 pass the `cccccccc…json` image fixture's download failed and exercised its documented fallback `url` row for the page URL rather than an image row. `not-a-capture.json` stays in `inbox` untouched because its name is invalid; it must not produce a row or move to `rejected`.
- **Evidence.** Record the two `db` rows, `inbox-files` before and after each import, the rejection toast's `state`, and screenshots in `PROOF.md`. Never print capture file contents beyond the probe text you wrote yourself.

## Gotchas

- Import is asynchronous after `import-inbox` exits: the handoff only asks the running app to scan. Poll the row and `inbox-files`; do not assert a fixed delay.
- If a crash prevents deletion after a successful save, a later scan can import the same file again. Because notes dedupe by exact body and quotes by trimmed quote text plus normalized source URL, the retry resolves `existing`, deletes the file, and opens the item instead of duplicating it.
- The importer's retry is local and small: non-transient save failures retry three times inside the pass (100 ms, then 300 ms) before rejection; library-busy or unavailable failures keep the file for a later scan, and a scan with retained files tries again after 10 s.
- A valid capture still imports while `inbox/rejected` is unsafe; only the rejection move is blocked. The elaborate symlink/junction containment legs are covered by `apps/desktop/src/capture/inbox.test.ts` and were proven on Windows in the feature PR, but are not part of the routine maintenance drive.
- `drop-inbox fixture` can also copy `not-a-capture.json`, which must remain untouched because its name is not a 64-hex capture name; do not count it as a rejection.
- Image captures can download before save, so use the note and malformed fixtures for a deterministic maintenance pass.
