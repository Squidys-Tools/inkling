# PDF viewer

A saved PDF keeps its own card, and **Open PDF** replaces the item's stage with a dark reader for the file itself: every page in one scrolling column, a page rail when there is more than one page, arrow-key paging, manual zoom with Fit, and a way back to the item's ordinary artwork. The sidebar and Info panel stay visible around the stage. Status: **driven** on 2026-12-14 on the Linux instabox with the harness's generated three-page PDF (open, rail page 2, ArrowRight to page 3, zoom 92%→117%, Fit back to 92%, Escape close and Close PDF close). Redriven end to end on 2026-12-24 on the Linux instabox: Open PDF, rail/keyboard page changes, zoom and fit controls, and close.

## Sub-features

- `pdf-open` the item page offers **Open PDF** only while the item has a local PDF file; opening loads the document without leaving the item route.
- `pdf-pages` all pages render in order, and a multi-page PDF gets the rail and `←`/`→` keyboard paging.
- `pdf-zoom` the zoom stepper changes the scale in 25-point steps from 50% to 300%, hides a direction at its limit, and **Fit** appears only after manual zoom.
- `pdf-close` the close button or `Escape` returns to the item stage with its ordinary controls still working.

## How to get to it (user POV)

- Save or import a PDF, open its item page, and choose **Open PDF** in the Info section.
- The first page starts fit to width. On a multi-page file the page rail and arrow keys choose the current page. The minus and plus buttons change zoom; after either is used, **Fit** offers the fit-to-width scale again.
- `Escape` or the close button returns to the item artwork.

## Driving it through the app

Preconditions: a seeded desktop run launched with `$I launch --pdf`. The harness writes a generated three-page `verification.pdf` for seed item `10` before Electron starts, because the real file picker cannot be automated. The PDF fixture is harness-generated and harmless; it is not a user document.

- Open the seeded PDF item: `$I command navigate to=/item/10`. `$I command click control=open-pdf`.
- Proof open: `$I snap <name>` shows the dark viewer, the first page content and the rail. `$I state` still reports route `/item/10` and includes controls `pdf-page-1`, `pdf-page-2`, `pdf-page-3` and `close-pdf`. The viewer replaces only the stage, so `open-pdf` and the other item-page controls outside the stage can still be listed and visible; they are not evidence that the viewer failed to open.
- Turn a page with the rail: `$I command click control=pdf-page-2`; then with the keyboard: `$I command press key=ArrowRight`. Prove the selected page from the screenshot or the visible page count (the rail's `aria-current` is not part of window state, and the Linux accessibility tree did not expose it in the 2026-12-14 pass).
- Zoom and fit: use agent-desktop for `Smaller (zoom)` or `Larger (zoom)` because these two buttons have no control id — for example `$I ad click "$($I ref button 'Larger (zoom)')"`. After one click `$I state` includes `pdf-fit`, and the tree's zoom `status` reads the manual percentage. Click `pdf-fit` and prove the pill returns to the fit percentage in the tree or screenshot.
- Close twice in separate passes if time allows: `$I command press key=Escape` and `$I command click control=close-pdf`. Each returns to the item artwork; `open-pdf` still is reachable because it lives in the Info panel.
- Evidence: `pdf-open`, `pdf-page`, `pdf-zoom` and `pdf-closed` screenshots, plus the relevant `state` and tree excerpts in `PROOF.md`.

## Gotchas

- The PDF fixture deliberately has three pages. A one-page file has no rail or keyboard paging, so it cannot prove the navigation surface.
- The zoom stepper's Smaller/Larger buttons are an existing product-side driveability gap: they are clickable in the accessibility tree but have no `data-control` and no control ids in `packages/contracts/src/controls.ts`. Do not hide that behind CDP or DOM surgery; use agent-desktop and report the gap separately.
- The page count text is intentionally `aria-hidden`; the rail buttons, visible page content and screenshots are the accessible evidence.
- `state.controls` reports only named controls. It can prove `open-pdf`, `pdf-fit`, `close-pdf` and `pdf-page-*`, but not the current zoom or selected page; use the accessibility tree and screenshots for those.
- The feature is separate from OCR/search. A visible rendered page proves the viewer, not that PDF text was indexed.
- The seed database's item `10` is a PDF shell with no file. Never update its database after launch; use `launch --pdf`, which writes the file and row before the app starts.
