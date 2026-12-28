# Tech stack

## Decision summary

inkling is a local-first desktop app built with Electron, React, TypeScript, Node.js and SQLite. The main process owns windows and the operating system; a library service, which can outlive the app, owns the database, search, the job queue and captures from outside; a worker process runs OCR, embeddings and extraction. The renderer stays portable enough for a web version: with web access on, the library process also serves the renderer, the assets and the same library RPC over a WebSocket to a paired browser.

## Application stack

| Area | Decision | Reason |
|---|---|---|
| Desktop shell | Electron | The same Chromium on Windows, macOS and Linux, so one design renders the same everywhere, with a narrow preload bridge |
| UI | React + TypeScript + Vite, with the React Compiler | Mature component ecosystem and future web portability; components re-render only when their inputs change |
| Styling | StyleX tokens and atomic CSS, Base UI headless primitives | One token set, no hand-written stylesheets, no theme to fight |
| UI state | TanStack Store atoms read through `useSelector` | The library store keeps cards by id and applies change events from the library, so one finished job re-renders one card |
| Forms | Controlled inputs on React state, or on a UI store when a draft must outlive its form | Each form has one to three fields. TanStack Form, tried in November 2026, made each form longer and adds 68 KB of minified JavaScript (`@tanstack/react-form` 1.33) |
| Routing | TanStack Router with hash history | Typed routes that work on `app://` and in the web preview |
| Processes | Main, plus a library service and its worker, both Electron's own binary running as Node | A long OCR or embedding run cannot slow a search, queries never wait behind window events, and quitting the app can free everything the UI holds |
| IPC contract | Effect RPC groups in `packages/contracts`, over Electron message ports and the service's local socket (`packages/rpc-electron`) | One typed, Schema-checked contract for every call and push event; the renderer gets a promise client |
| Database | SQLite through `@effect/sql-sqlite-node`, with migrations on `node:sqlite` | Typed queries and transactions over one serialized connection; migrations and FTS5 stay plain SQL |
| Exact search | SQLite FTS5 | Local full-text search across titles, descriptions, note bodies, OCR text and metadata |
| Asset storage | Plain files beside the database, one folder per item under `assets/items/<id>/` | An item's files export, restore and delete together |
| Background work | A job queue persisted in SQLite with leases, run by the library service | Retryable processing without blocking the UI |

## Processes and Effect

Main owns only what Electron requires: windows, the native menu, dialogs, context menus, the `app://` protocol, deep links and updates. It never opens the database. The library service (`apps/desktop/src/service`) is the only owner of the library: database, search, job queue, the capture receiver, the inbox import and the screenshot folders. It runs without Electron's windows, as Electron's binary with `ELECTRON_RUN_AS_NODE`, and forks the worker it calls. The app starts it when none is running and connects over a Unix socket in the library folder, or a named pipe on Windows. Both ends prove they hold the random token in `service.token` without sending it, so no other user of the computer can drive the library or pose as it. Each window gets a connection of its own, which main carries to the message port the renderer already speaks. A service left by another build is told to stop and replaced, a service that crashes is started again, and the queue's leases recover the jobs a crash interrupted. The service asks the app for what needs a window or the operating system: showing a card, asking to pair a browser (opening inkling if it is closed), driving the window and system thumbnails.

The capture receiver also lets local programs that hold its pairing token drive the window: run its commands, navigate, open a card's, Pile's or Trail's menu and choose from it, answer a confirm, type and press keys, read what it shows (route, open dialogs, focus, reachable cards, the open menu and confirm, toasts) and take its screenshot. Typing and key presses arrive as real input, after main focuses the page, which raises the window: Chromium drops input to an unfocused one. It refuses those from any request with an `Origin`, so a paired extension can save but not drive or read the window, and leaves them out of the capture rate limit, since a driver asks after every step.

**Keep running in the tray** (Settings → Browser extension, off by default) decides what quitting does. Off, the app tells the service to stop, and the service also stops by itself ten seconds after an app disappears. On, the app only disconnects: every Electron UI process exits, the service stays with the small Rust tray helper (`apps/companion`) beside it, and a login entry (the Windows Run key, a macOS LaunchAgent, or the Linux XDG autostart directory) starts inkling with `--background` at sign-in. With no app connected, the service restarts its worker after a minute without work, which gives back the memory of the models it loaded. Web access, when on, keeps serving from the service; access from a phone and screen capture need the app open. The tray's Quit ends the app and the service. The setting is in `background.json`, and the switch of the earlier capture companion carries over to it. On an AppImage the service is a run of the image of its own, since the first run's mount goes with it. Portable and unpackaged builds never keep running or register a login entry.

Before a verified update is installed, the app stops the service, so no process of the old version holds the library or its files; a canceled or failed handoff starts it again. The Windows installer starts inkling in the background after an update, installed or undone, when the login entry exists, and the Debian removal script stops the service and tray helper and removes marked autostart entries. If the installer process itself is destroyed, nothing restarts inkling before the next sign-in.

Launch intent is explicit rather than inferred from argv in each handler. A launch whose only intent is `--import-inbox` is a background run: no main window is created, the inbox import must finish (including retained-file retries), then main waits on the desktop-only `waitForIdleJobs` RPC and quits through the ordinary drain. `--background`, the sign-in launch, is the same background run. When keeping it running is on, neither waits: the app hands over to the service and quits. That RPC's idle snapshot counts persisted pending and processing rows of every kind, including silent media jobs and retry-delayed rows, ignores terminal failed rows, and also requires startup backfill scans to be current so a scan cannot enqueue work just after the check. A normal second-instance launch, a capture deep link, or macOS `activate` is user-visible intent: before automatic quit starts it creates or shows the main window and makes the foreground lifecycle absorbing, so a foreground `--import-inbox` only imports. An import-only second-instance delivery does not open a window. Hidden internal windows such as remote access are never user-visible intent and cannot cancel the background run, while on Windows and Linux `window-all-closed` quits only a foreground run so one of those hidden windows cannot end it early either.

Once the background lifecycle reaches quitting, the dying process no longer accepts work it cannot finish. User-visible and import-only handoffs arriving in that phase are coalesced into one deferred relaunch intent instead: any ordinary launch, capture deep link, `open-url` or `activate` makes the replacement foreground and carries every capture deep link forward; import-only handoffs otherwise relaunch one background `--import-inbox` process because their capture envelopes are already durable in the inbox. The relaunch is scheduled at most once, only after cleanup succeeds and the final quit is underway, and its argv preserves the original invocation's profile-affecting arguments (including either `--user-data-dir` form) while stripping the consumed `--import-inbox` and original deep links; on an AppImage the relaunch explicitly uses the outer image path rather than the temporary mount. Background cleanup gets one automatic retry after one second; each attempt is bounded at 30 seconds. If cleanup still cannot finish, main force-kills the library service, taking its worker with it (their leases make the interruption recoverable), and deliberately exits nonzero instead of staying invisible or leaving orphaned storage processes behind. That failure exit does not relaunch a deferred handoff, because a process whose storage or capture cleanup could not finish cannot prove the replacement would start from safely released resources; this is the deliberate residual boundary. A handoff that Electron delivers only after the relaunch call and final quit sequence have already committed is outside the process's control, but the replacement arguments are computed at that final commit point so every handoff already received is included.

On Windows, `inkling-install.exe` (`apps/installer`) puts the app's files in place. The NSIS installer carries it and calls it instead of electron-builder's own uninstall-then-copy, through a hook in `patches/app-builder-lib`, while NSIS keeps the registry entries, shortcuts and uninstaller. Two nightlies usually differ in a handful of files, and electron-builder compresses each file on its own, so it reads the app straight out of the installer, compares each file's size and CRC-32 with the installed one, and unpacks only those that differ, into `.update` in the install folder, while inkling may still be running. Then it asks inkling to close, and ends the tray helper the way its Quit does so that a service running without the app closes too, with 15 seconds to finish captures and shut the library before either is stopped, and moves each file in with one atomic rename. The old files stay as hard links until the last one is in, behind a journal: a file that cannot be replaced puts the old version back, and so does the next login (`RunOnce`) or the next setup run after a power cut. An update that fails starts the old version again. For an update downloaded inside inkling, main has the installed `inkling-install.exe` do the comparing and unpacking as soon as the download is verified (`apps/desktop/src/updates/windows-swap.ts`). On restart it hands over to a copy of that program in `.update`, which checks the unpacked files against the installer again, swaps them in, starts inkling, and only then runs the NSIS installer behind it, which finds the files in place and just registers the version. When any of that cannot run, main starts the NSIS installer as before. The installer keeps itself as a hard link in `%LOCALAPPDATA%\inkling-updater`, where electron-updater reads it to download only the changed blocks of the next one. Every packed file must therefore stay a block of its own in an uncompressed payload: solid compression or a compressed NSIS payload breaks both.

The library service and worker are built on [Effect](https://effect.website) so leases, timeouts, retries, and shutdown come from one tested runtime instead of hand-rolled timers and flags. Each job kind has a timeout, so a hung model or decoder fails its job instead of stalling the queue. Effect stops at the UI edge: the renderer calls the library through a promise client generated from the RPC groups.

URL ingestion downloads through Effect's HTTP client, which retries rate limits, gateway errors, and dropped connections, waits at least as long as a `Retry-After` header asks, and stays inside the 15-second capture budget. Redirects stay manual so each hop passes the private-network check before it is followed.

## Styling

Components style themselves with `stylex.create` against the tokens in `packages/ui/src/tokens.stylex.ts`, and the only CSS shipped is what StyleX generates. Without stylesheets, global resets go on `<html>` and `<body>` through `stylex.props`, the reader turns sanitized article HTML into React elements with a StyleX style per tag, TipTap nodes get StyleX class names through their extensions, and fonts register through the `FontFace` API. Base UI supplies behavior and accessibility for dialogs, menus and buttons, with no theme of its own.

Floating controls over the library are glass: one `Glass` component in `packages/ui`, a CSS `backdrop-filter`. The compositor redraws a backdrop-filter layer whenever what is under it moves, so at most three glass surfaces are on screen, none resizes while it animates, and cards are never glass. The library's top and bottom edges blur the cards under them with five stacked `backdrop-filter` layers each, 30px tall; on an Intel Iris Xe a scrolling grid held 75 fps with 70px strips, and dropped frames at ten layers.

## Article extraction

inkling extracts articles with Defuddle, the extractor behind Obsidian Web Clipper, instead of writing or forking a readability parser. Defuddle returns cleaned HTML plus metadata such as title, author, domain, image, publication date and schema.org data, and runs in Node.

The URL job fetches the page, runs Defuddle, sanitizes the result, passes embeds through the allowlist in `packages/ingestion/src/embeds.ts`, and stores the cleaned HTML, text and metadata on the item. Article images stay remote URLs; nothing caches them locally yet.

Do not modify Defuddle until real corpus testing shows a repeatable problem. Prefer configuration, site-specific extractors, and a post-processing layer.

## OCR

Tesseract is the OCR engine. Its output is stored as searchable text on the item, not shown as a separate AI artifact, so the user can search for words in an image or screenshot.

Keep the OCR interface replaceable, so language packs, preprocessing or another engine can be added without changing the item model.

## Local AI architecture

AI is a background service, not a frontend concern.

```text
Capture (writes the item and queues its jobs)
  -> Article extraction / OCR / PDF text / thumbnails and posters
  -> Text and image embeddings
```

SQLite triggers keep the FTS5 index in step with each write, so no job updates it. Trails are evaluated when they load, not when an item changes.

### Runtime choices

| Capability | Choice |
|---|---|
| OCR | Tesseract |
| Text and image embeddings | Nomic Embed Text and Vision v1.5 through local ONNX Runtime; [models.md](models.md) has the details |
| PDF extraction | PDF.js text extraction, then Tesseract on rendered pages for scanned PDFs |
| Vector search | A linear scan over stored vectors |
| Image concepts (planned) | Deterministic image analysis plus a vision or embedding model |
| Summaries (planned) | An optional quantized local LLM through llama.cpp |

ONNX Runtime runs the models on the CPU, with no GPU execution provider configured. llama.cpp suits a bundled or downloaded quantized language model and has Windows builds and a local server.

Benchmark `sqlite-vec` before making it a dependency: it is pre-1.0 and may break between releases.

## Model selection policy

Evaluate models on the benchmark corpus in `benchmarks/`, not by reputation. Revisit the Nomic pair if semantic search relevance, image similarity relevance, CPU time, RAM use, GPU acceleration, download size, cold-start time or batch processing time falls short.

The planned model selection supports three modes:

1. Baseline CPU mode.
2. Standard mode for typical 16 GB machines.
3. Accelerated mode when a supported GPU is available.

## Data, backup, and security

An export is a SQLite snapshot, the asset files its items reference, and a manifest, so it carries source URLs, cleaned article content, notes, Piles and Trails. A restore imports items, Piles, Trails, memberships and Trail exclusions but not the snapshot's embeddings: it queues an embedding for every item it imports, OCR again for images and PDFs, and a thumbnail or poster for any image or video without one.

Web access (`packages/library/src/web-host.ts`) binds only to `127.0.0.1`. The pairing token lives in `web-access.json` beside the database, never in it, so an export does not carry it. Assets and the `/rpc` socket need the HttpOnly, SameSite=Strict cookie the pairing link sets, and the socket also needs an `Origin` matching the request's host or `X-Forwarded-Host`, so another site open in the same browser cannot drive the library. A browser gets `WebLibraryRpcs`, which leaves out every call that names a path on the host and the web access controls.

A self-hosted library (`packages/library/src/serve.ts`) runs the same library server under Bun with no Electron: it forks the worker (`packages/jobs/src/serve-worker.ts`) as a child process and speaks the worker RPC over the child's IPC channel (`ipcPort`, advanced serialization so bytes stay bytes), under the same restart policy as the desktop's utility processes (`supervise`). It has no shell thumbnailer, so video posters come from the local decoder alone. `bun run serve:rust` runs the Rust service with `--serve` in its place, and `tools/contract/rust-serve.test.ts` holds that to the same flags, terminal output and links.

Access from other devices lets the hosted app (app.getinkling.dev, built with `vite --mode hosted`) open a library over WebRTC, with nothing of the library on our servers:
- **The desktop peer.** Main opens a hidden, sandboxed window on web access's own `peer.html`. This keeps Chromium's WebRTC stack out of Node. The page bridges each trusted connection's `rpc` data channel to the local `/rpc` socket, and each `asset` data channel to `/library-assets/`, using the web access pairing cookie.
- **Signaling.** `packages/signal` is a Cloudflare Worker with one Durable Object per room. It only relays offers, answers and candidates, and it hands browsers STUN, or Cloudflare TURN when a TURN key is set. The room id is a hash of the pairing key. The key itself travels only in the link's `#` fragment, which no server sees.
- **Trust.** A browser must come from an allowed origin with a Clerk session. Each side then proves the pairing key with an HMAC over both DTLS fingerprints (`apps/renderer/src/remote/keys.ts`) before any RPC flows, so neither signaling nor TURN can join or read a connection.
- **The hosted page.** Its service worker answers `/library-assets/` by asking the page, which fetches each asset over its own data channel. This lets `<img>` and range requests work unchanged.

Treat all fetched HTML as untrusted. Sanitize article HTML before rendering, allowlist iframe providers, and strip scripts, event handlers, unsafe URLs and untrusted `srcdoc`. Keep remote content isolated from Electron's privileged main process, and do not expose arbitrary filesystem or shell commands through the preload bridge.

## Update checks

The packaged app checks GitHub Releases once per launch and whenever the user selects Check for updates in Settings; it never checks on a schedule. GitHub receives the request from the device and the app name and installed version in its HTTP user agent, but no library data. An available update then appears in the sidebar. By default it downloads only when the user selects it; the **Automatic updates** setting is off by default. When it is on, the update downloads after a check finds it (or immediately when the setting is turned on after one is already available), and the verified download installs only as inkling quits, never in the middle of a session; automatic installation does not relaunch the app. Quit-time eligibility is fixed when quit begins: work active then never installs for that quit, even if it finishes during shutdown, and no new automatic download starts after quit begins. A successful check that no longer offers the downloaded version withdraws its ability to install. Every download checks the feed once more first, and the feed's SHA512 hashes protect downloads over HTTPS but do not establish publisher trust. Companion shutdown does not change those update rules: installation still happens only after verification and, for automatic updates, only as inkling quits. [development.md](operations/development.md#updates-and-releases) covers channels, the Debian authorization prompt, and releases. The macOS app is ad-hoc signed rather than signed with an Apple Developer ID, so it never checks for updates: Squirrel.Mac installs only an update signed by the running app's Developer ID. Turning them on takes a Developer ID signature, the `zip` target that Squirrel.Mac downloads, and removing the macOS cases from `updateDisabledReason` and from the release workflow's uploaded update feeds.
