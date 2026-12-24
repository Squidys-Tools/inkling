# Auto-import

Settings > Auto-import (called Screenshots before 2026-12-16) watches one or more folders and automatically imports new PNG/JPEG/WebP images. The multi-folder add/remove flow is not driven yet; the renamed settings surface and the single-folder flow below were. Status: **driven** on 2026-12-17 on Windows 11 with `launch --screenshots`: the scratch folder was preconfigured because the native folder picker is outside the accessibility driver, `drop-screenshot probe` wrote a PNG while the app ran, and the row appeared with source label `Screenshots`, title `Screenshot - 2026-12-03 09.45.00.png`, and `screenshotHash`. The native picker itself is not driven. The single-folder flow was redriven on 2026-12-18 on Windows 11, including the Off leg: a file dropped while Off never imports, and turning On does not pick it up (it is checkpointed), while a unique-byted file dropped while On imports within about ten seconds. Redriven end to end on 2026-12-24 on the Linux instabox: the preconfigured folder import wrote the expected screenshot row and hash, and Settings showed Auto-import on with the single-folder remove control disabled and Add folder reachable.

## User flow

Open **Settings > Auto-import**. The section has an Off/On segmented control (`auto-import`), a count of files saved this session, and a Folders list: each folder's path, its status message when it is missing or failing, and a Remove button (`remove-auto-import-folder-<index>`, disabled when it is the only folder left), then `add-auto-import-folder`, which opens the native folder picker. When On, copying a new supported image into any listed folder imports it without further UI. Files already in a folder are checkpointed, not imported, when import turns on or the folder is added. An earlier single-folder `screenshot-import.json` (`directory` and `seen`) is read as a one-folder list and rewritten in the `folders` shape on the next save.

## Verification

Preconditions: launch with `--screenshots`, not a plain seeded launch. This writes `.dev/verify-inkling/<run>/library/screenshot-import.json` pointed at the sibling scratch `screenshots/` folder before the app starts. Never use or write the developer's real screenshot folder.

- `$I screenshot-folder` prints the scratch watched folder.
- `$I drop-screenshot probe` writes a tiny PNG named `Screenshot 2026-12-03 094500.png` there. Alternatively pass an existing image path and optional plain file name.
- Poll read-only: `SELECT kind,title,source_label,archived,json_extract(metadata,'$.screenshotHash') hash FROM items WHERE source_label='Screenshots' AND title LIKE 'Screenshot - 2026-12-03%' LIMIT 1` -> kind `image`, title `Screenshot - 2026-12-03 09.45.00.png`, source label `Screenshots`, archived `0`, non-null hash. Everything count rises by one; `$I shot <name>`.
- Open Settings > Auto-import and check the On radio is checked and the session count/status is visible. Do not click `add-auto-import-folder`: it opens the native picker.

## Sharp edges

- Files already present when the watcher starts are checkpointed as seen, so write test files only after launch.
- The watcher ignores unsupported extensions, zero-byte files, and repeated writes of the same file.
- A screenshot matching an archived ordinary image restores that row rather than creating a duplicate; the desktop announces that save so Everything/Trash counts update immediately (the #558 fix). When driving this leg, create and archive an ordinary image through a real capture path first, then drop byte-identical content under a different screenshot file name.
- Byte-identical content under a different file name still dedupes against an active image the library already has: the save reports nothing added, no row appears and nothing visible changes (proven 2026-12-18 — a copy of the probe PNG under a probe-specific name never produced a row while the original probe's row was active). Probe with unique bytes; `drop-screenshot probe` always writes the same tiny PNG, so only its first import in a library produces a row.
