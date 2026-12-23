// The screenshot overlay: what its page and main say to each other, and the geometry both
// sides share, so the size the overlay shows is the size main crops. Keep it free of runtime
// imports: the overlay's sandboxed preload bundles it.

export type Point = { x: number; y: number };
export type Size = { width: number; height: number };
export type Region = Point & Size;

/** What the person chose on an overlay. A region is in that overlay's CSS pixels. */
export type ScreenshotChoice =
  | { kind: "region"; region: Region }
  /** The whole display under the pointer. */
  | { kind: "screen" }
  | { kind: "cancel" };

/** How Add → Screen ended; the renderer saves the PNG through its own capture path. */
export type ScreenCaptureResult =
  | { status: "captured"; png: Uint8Array }
  | { status: "canceled" }
  /** macOS has not given inkling screen recording. */
  | { status: "needs-permission" }
  | { status: "unavailable" };

/** What the overlay's preload exposes as `window.inklingScreenshot`. */
export type ScreenshotOverlayBridge = {
  /** The frozen display this overlay covers, as PNG bytes. */
  frame: () => Promise<Uint8Array | null>;
  /** The frame has painted; main shows every overlay once all have. */
  ready: () => void;
  choose: (choice: ScreenshotChoice) => void;
};

/** A drag narrower or shorter than this, in CSS pixels, is a click and saves nothing. */
export const minimumDrag = 4;

/** The rectangle a drag from `from` to `to` spans, whichever way it went. */
export function regionBetween(from: Point, to: Point): Region {
  return {
    x: Math.min(from.x, to.x),
    y: Math.min(from.y, to.y),
    width: Math.abs(to.x - from.x),
    height: Math.abs(to.y - from.y),
  };
}

export const isDrag = (region: Region) =>
  region.width >= minimumDrag && region.height >= minimumDrag;

/**
 * What releasing a drag saves: its region, or nothing for a click or a sliver, so a stray
 * click never saves the whole screen. The whole display is only ever chosen on purpose.
 */
export function releaseChoice(from: Point, to: Point): ScreenshotChoice | null {
  const region = regionBetween(from, to);
  return isDrag(region) ? { kind: "region", region } : null;
}

const clamp = (value: number, max: number) => Math.min(Math.max(value, 0), max);

/**
 * The pixels of a display's screenshot that `region`, in the overlay's CSS pixels, covers.
 * `view` is the display in DIPs and `image` its screenshot in pixels. Their ratio is the
 * display's scale factor, read from the frame rather than the OS, so 125% and mixed-DPI
 * displays line up with what was captured. Clamped to the image; null when nothing remains.
 */
export function regionPixels(region: Region, view: Size, image: Size): Region | null {
  const { x, y, width, height } = regionBetween(
    { x: region.x, y: region.y },
    { x: region.x + region.width, y: region.y + region.height },
  );
  if (![x, y, width, height, view.width, view.height].every(Number.isFinite)) return null;
  if (view.width <= 0 || view.height <= 0) return null;
  const scaleX = image.width / view.width;
  const scaleY = image.height / view.height;
  // Each edge rounds on its own, so two regions that share an edge share its pixel column.
  const left = Math.round(clamp(x, view.width) * scaleX);
  const top = Math.round(clamp(y, view.height) * scaleY);
  const right = Math.round(clamp(x + width, view.width) * scaleX);
  const bottom = Math.round(clamp(y + height, view.height) * scaleY);
  if (right <= left || bottom <= top) return null;
  return { x: left, y: top, width: right - left, height: bottom - top };
}

/** A display's size in physical pixels. */
export const nativeSize = (bounds: Size, scaleFactor: number): Size => ({
  width: Math.round(bounds.width * scaleFactor),
  height: Math.round(bounds.height * scaleFactor),
});
