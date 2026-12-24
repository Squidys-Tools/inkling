# Screenshot capture (Add → Screen)

**Add** → **Screen** takes a screenshot with inkling out of the way: every inkling window turns transparent (Windows, macOS) or hides (Linux), each display freezes into a frameless always-on-top overlay titled `Take a screenshot`, and the person either drags a region on the frozen screen or takes the whole display. The PNG saves through the ordinary file-capture path as a file named `screenshot-<epoch ms>.png`, so the card appears at once and OCR, thumbnails and embeddings run as background jobs. Status: **driven** on 2026-12-23 on Windows 11 (overlay state, Whole screen save of a 3440×1440 PNG, cancel saving nothing). Region drags cannot be API-driven — pointer drags are OS input — and are unit-tested geometry (`regionPixels`/`releaseChoice` in `packages/contracts/src/screenshot.ts`); the overlay's buttons and keys are what this file proves. Redriven end to end on 2026-12-24 on the Linux instabox: Add > Screen hid inkling, the overlay buttons were reachable, whole-screen save wrote the expected image row, and cancel saved nothing.

## Sub-features

- `screenshot-overlay` the overlay covers every display at once, one window per display, above the taskbar/menu bar, and inkling's own windows are out of the picture while it is up.
- `screenshot-region` a drag of at least 4×4 CSS pixels (`minimumDrag`) saves that region on release; Enter saves the region being dragged. A click or a thinner sliver saves nothing and leaves the overlay up for a real drag — a stray click never saves the whole screen.
- `screenshot-whole` the **Whole screen** button or Space saves the whole display under the pointer.
- `screenshot-cancel` the **Cancel** button or Escape saves nothing; closing or crashing an overlay also cancels.
- `screenshot-save-file` a capture becomes an image item titled `screenshot-<epoch ms>.png` with source label `image/png` and **no** `screenshotHash` — by design, since the dedupe-by-content identity belongs to [watched-folder auto-import](./screenshot-autoimport.md), not to a capture the user just framed themselves.

## How to get to it (user POV)

- Open the **Add** menu and choose **Screen**. Drag across what you want and let go — the size label by the dragged corner reads the pixels, such as `812 × 460` — or press Space for the whole display, Escape to leave.

## Driving it through the app

Preconditions: any launched desktop run. The overlay is a separate window, not part of the main window's tree: `$I windows` lists it as `other` while it is up. The app itself answers the overlay's two controls and describes it in `state`, so no accessibility driving is needed or possible for the buttons.

- **Open.** `$I command click control=add`, then `click control=add-screenshot` (the Add menu's `Screen`/`Screenshot` choice). There is a beat while the displays are captured; then `state.dialogs` includes `Take a screenshot` and `state.controls` gains `screenshot-save` (label `Whole screen`) and `screenshot-cancel`. `$I shot <name>` — not `snap`, which captures only the main window — shows the frozen screen. Count items first: `$I db "SELECT COUNT(*) n FROM items"`.
- **Whole screen.** `$I command click control=screenshot-save` → the overlay closes, inkling's window comes back, and a new image row appears: `$I db "SELECT kind,title,source_label,json_extract(metadata,'\$.screenshotHash') hash FROM items ORDER BY created_at DESC LIMIT 1"` → kind `image`, title `screenshot-<digits>.png`, source label `image/png`, hash `null`. `$I snap <name>` once the card renders. On a multi-display machine the saved display is the one under the pointer.
- **Cancel.** Repeat the open and `click control=screenshot-cancel`: the count is unchanged and no row appears. (Escape is the person's key inside the overlay window, but `press` delivers to the main window, so the control is the program's way.)
- **Region.** Not API-driveable: a region is chosen by an OS pointer drag, which this harness does not inject. The geometry — a CSS-pixel drag to scaled, clamped, edge-rounded crop pixels — is covered by unit tests.

## Gotchas

- While the overlay is up, `screenshot-save`/`screenshot-cancel` are answered by the desktop's main process itself, not the renderer — they settle the session even though the overlay's page never sees a program click. `state.controls` still lists the main window's own controls alongside them; acting on those is not part of this drive, since inkling's windows are transparent or hidden for the person.
- `snap` keeps working while the overlay is up but shows only the main window (transparent on Windows — it captures inkling, not the frozen display). Use `shot` for evidence of the overlay itself.
- The first capture on macOS asks for Screen Recording permission; until granted, frames show only the wallpaper and the app reports `needs-permission` with guidance text instead of saving. Linux hides inkling's windows outright, so they can flash.
- In the web preview there is no desktop capture: Add → Screen falls back to the browser's `getDisplayMedia` picker, which is OS/browser UI this driver does not reach.
- A second capture request while one is open answers `canceled` at once; the overlay is one session at a time.
- The saved file goes through `captureFiles` like any drop or paste: if a capture seems missing, check the error toast before blaming the overlay.
