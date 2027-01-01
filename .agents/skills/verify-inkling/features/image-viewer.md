# Image viewer

A saved image opens on its own picture stage. The image is fitted to the stage at first. Clicking it zooms to 100% and clicking again fits it; pinch zooms and dragging pans. A small pill shows the current zoom percentage. If the original cannot be decoded, Inkling uses its thumbnail when one exists and otherwise shows a titled image placeholder. Images have no Edit toggle. Leaving the stage releases the full-size decode.

## User path

- Open an image card. The picture key is `detail-picture` once decoded.
- Click the picture to toggle zoom. Pinch and drag are pointer gestures, not keyboard shortcuts.

## Prove it live

The interactive demo fixture round-trips image rows as notes, so it is not valid free-form proof of this feature.

1. Run the focused Runtime test below for decode, fitted size, and click zoom.
2. Render static scene `site-detail` for the visual detail presentation with a sample image.
3. If a future fixture preserves image rows and files, open one live, inspect `detail-picture`, click zoom in and out, snapshot both states, and audit.
4. Pinch and drag have no dedicated current automated test; prove them with a focused Runtime input test when changing them.

## Automated coverage

- `cargo test -p inkling-app --test picture_zoom`: a real sample image decodes, starts fitted below 100% in a short viewport, one click zooms to 100%, and the next fits it again.
- Static scene `site-detail` covers the visual detail layout.
- There is no dedicated current test for thumbnail fallback after a decode failure, pinch zooming, or drag panning; say so when changing them.

## Left out

Image codec support, color fidelity, and very large image memory behavior are image/host integration. The Runtime test proves stage behavior with a bundled sample, not every decoder.
