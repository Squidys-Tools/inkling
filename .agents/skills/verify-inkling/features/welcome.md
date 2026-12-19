# Welcome tour

The first launch over an unfinished library opens a five-screen welcome (`#/welcome`) that demos the app's core moves. `Continue` advances, `Back` returns, `Skip` leaves at any point, and the last screen's `Open my library` enters the library. Finishing writes `app_settings.onboarding_completed = '1'`, so the next launch goes straight to the library. Status: **driven** on 2026-11-19 (all five screens, `Open my library`, the persisted flag, the `Show again` replay, `Skip`) and again on 2026-12-14. Not driven: each screen's animated demo (motion is asserted only by watching the tree settle).

## Sub-features

- `welcome-screens` five screens, each advancing on `Continue`; `Back` appears from screen two.
- `welcome-skip` `Skip` or Escape leaves the tour and finishes onboarding the same way.
- `welcome-finish` the last screen's `Open my library` completes the flag and lands on `#/`.
- `welcome-replay` Settings > General > About inkling > `Replay welcome tour` replays it; finishing a replay returns to the page it sat over.

## How to get to it (user POV)

- The app's first launch (when `onboardingCompleted` is false). In a verification run: `launch --empty` — the seeded run has completed onboarding, so it never shows the tour. Settings > General replays it.

## Driving it through the app

Preconditions: `$I launch --empty` (unseeded library). `doctor` accepts `Skip` as the ready marker on an unseeded run; the shell under the welcome overlay is `inert`, so the sidebar's `Everything` link is not the marker here. `state.route` is `/welcome`.

- **Screens.** `state.controls` lists `welcome-next` (`Continue`) and `welcome-skip`; from screen two `welcome-back` joins. `$I command click control=welcome-next` four times walks all five, reading `state` between clicks; on the last screen `welcome-next` is labeled `Open my library`, and a static `Settings › Library › Export a copy` breadcrumb shows under `nav "Where to export"`.
- **Finish.** `click control=welcome-next` on the last screen lands on `/` with no cards and the same flag. `$I snap <name>`. Driven through the `Show again` replay on the Linux box on 2026-12-05 (four advances, `Back`, finish, the flag).
- **Replay.** After finishing, `$I command openSettings` opens General; its control is `show-welcome` (`Replay welcome tour`). `$I command click control=show-welcome` lands back on `/welcome`. `welcome-replay` is only the sub-feature name, not a control id. Driven with all five screen screenshots on the Linux box on 2026-12-14.
- **Skip, in its own run.** It ends the tour, so prove it on a fresh `launch --empty` instead of finishing: `$I command press key=Escape` leaves the tour from any screen: route `/`, and `$I db "SELECT value FROM app_settings WHERE key='onboarding_completed'"` → `1`. Driven through the app on the Linux box on 2026-12-05. Shortcut commands and `navigate` are declined while `/welcome` shows; `click` and `select` are not.

## Gotchas

- A seeded run never shows the tour — its library already carries `onboarding_completed`. Verify only on `--empty`.
- Automatic first-launch opening is desktop-only (`useFirstRun` checks `desktop`), but the Settings > General replay navigates to the shared `/welcome` route without a desktop check, so the tour is reachable in the web preview that way — finishing there navigates back without writing the flag (the write is `desktop`-gated). A failed `onboardingCompleted` check counts as complete, so the welcome can't trap the user.
- While `#/welcome` is shown, all shortcuts, menu commands and mouse back/forward buttons are suppressed (`useCommands` returns early), so Ctrl+K etc. do nothing — don't diagnose that as a broken search.
- Screen transitions animate; the button names stay stable (`Continue`/`Back`/`Skip`), so ref-lookup still works mid-transition — but while a screen leaves (~320 ms) `go()` returns early and the outgoing stage is `pointer-events:none`, so a burst of `click control=welcome-next` silently drops the ones inside the exit window; read `state` between advances.
