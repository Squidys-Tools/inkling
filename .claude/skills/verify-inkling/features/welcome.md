# Welcome

The first launch over an unfinished library opens one welcome screen (`#/welcome`) inside the app frame, with the sidebar still live: the three ways to save (paste, drop, Add), where the library lives (the real folder, from `status.databasePath`, in the desktop app), and two actions, `Add a few samples` and `Start empty`. Showing it writes `app_settings.onboarding_completed = '1'`, so the next launch goes straight to the library however the user leaves. Status: **driven** on 2026-12-21 on Windows 11 in the full app: first launch on `/welcome` wrote `onboarding_completed`, Start empty landed on `/` with zero items, Settings replay returned to `/welcome`, Add samples saved the eight sample rows (five images, one note, one PDF and one quote) and showed `remove-samples`, and Remove samples left zero sample rows with its `Samples removed` toast. Redriven on 2026-12-23 on Windows 11: Start empty wrote `onboarding_completed` and landed on `/` with zero cards, Settings replay returned to `/welcome`, Add samples saved the same eight rows, and Remove samples left zero sample rows while a hand-saved inbox note survived. Redriven end to end on 2026-12-24 on the Linux instabox in fresh empty run `my1ehj0k-f507`: Start empty, Settings replay, Add samples including search, Remove samples, and database counts at each step.

## Sub-features

- `welcome-start-empty` `Start empty` or Escape lands on `#/` (an empty library shows its own empty state with the ways to save).
- `welcome-add-samples` `Add a few samples` lands on `#/` and saves eight samples through `saveFile`, `createNote` and `createQuote` with `sample: true`; their cards appear as each save lands, and a banner above Everything offers `Remove samples` while any is left.
- `welcome-capture` a paste or a drop on the welcome saves as it would in the library and lands on `#/`.
- `welcome-replay` Settings > General > About inkling > `Show welcome` shows it again.

## How to get to it (user POV)

- The app's first launch (when `onboardingCompleted` is false). In a verification run: `launch --empty` — the seeded run has completed onboarding, so it never shows the welcome. Settings > General shows it again.

## Driving it through the app

Preconditions: `$I launch --empty` (unseeded library). `doctor` accepts `Start empty` as the ready marker on an unseeded run, or `Everything` once the drive has left the welcome. `state.route` is `/welcome`.

- **Start empty.** `$I command click control=welcome-start-empty` → route `/`, no cards, and `$I db "SELECT value FROM app_settings WHERE key='onboarding_completed'"` → `1`.
- **Samples.** On a fresh `launch --empty`, `click control=welcome-add-samples` → route `/`; `$I db "SELECT count(*) FROM items WHERE json_extract(metadata, '$.sample') = 1"` → `8`; `state.controls` lists `remove-samples`. After the jobs settle, search for "wave" or "Kyoto" finds a sample. `click control=remove-samples` → that count is `0`, and items saved by hand are still there.
- **Replay.** `$I command openSettings`, then `click control=show-welcome` lands on `/welcome`.

## Gotchas

- A seeded run never shows the welcome — its library already carries `onboarding_completed`. Verify only on `--empty`.
- Automatic first-launch opening is desktop-only (`useFirstRun` checks `desktop`). In the web preview, `?empty#/welcome` opens it over an empty in-memory library; the flag write is `desktop`-gated. A failed `onboardingCompleted` check counts as complete.
- Shortcuts and commands run on the welcome as anywhere else: it has nothing left to finish.
