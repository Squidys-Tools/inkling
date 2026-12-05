# Screenshot auto-import

Settings > Screenshots can watch one folder and automatically import new PNG/JPEG/WebP screenshots. Status: **driven** on 2026-12-03 on Windows with `launch --screenshots`: the scratch folder was preconfigured because the native folder picker is outside the accessibility driver, `drop-screenshot probe` wrote a PNG while the app ran, and the row appeared with source label `Screenshots`, title `Screenshot - 2026-12-03 09.45.00.png`, `screenshotHash`, and Everything count 100. The native picker itself is not driven.

## User flow

Open **Settings > Screenshots**. The section has an Off/On segmented control, the watched-folder path/status, a count of files saved this session, and a folder chooser. When On, copying a new supported image into the watched folder imports it without further UI.

## Verification

Preconditions: launch with `--screenshots`, not a plain seeded launch. This writes `.dev/verify-inkling/<run>/library/screenshot-import.json` pointed at the sibling scratch `screenshots/` folder before the app starts. Never use or write the developer's real screenshot folder.

- `$I screenshot-folder` prints the scratch watched folder.
- `$I drop-screenshot probe` writes a tiny PNG named `Screenshot 2026-12-03 094500.png` there. Alternatively pass an existing image path and optional plain file name.
- Poll read-only: `SELECT kind,title,source_label,archived,json_extract(metadata,'$.screenshotHash') hash FROM items WHERE source_label='Screenshots' AND title LIKE 'Screenshot - 2026-12-03%' LIMIT 1` -> kind `image`, title `Screenshot - 2026-12-03 09.45.00.png`, source label `Screenshots`, archived `0`, non-null hash. Everything count rises by one; `$I shot <name>`.
- Open Settings > Screenshots and check the On radio is checked and the session count/status is visible. Do not click the folder chooser.

## Sharp edges

- Files already present when the watcher starts are checkpointed as seen, so write test files only after launch.
- The watcher ignores unsupported extensions, zero-byte files, and repeated writes of the same file.
- A screenshot matching an archived ordinary image restores that row rather than creating a duplicate; the desktop announces that save so Everything/Archive counts update immediately (the #558 fix). When driving this leg, create and archive an ordinary image through a real capture path first, then drop byte-identical content under a different screenshot file name.
