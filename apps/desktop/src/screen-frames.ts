import { nativeSize, type Size } from "@inkling/contracts/screenshot";

type DisplayLike = { id: number; size: Size; scaleFactor: number };
type SourceLike = { display_id: string; thumbnail: { getSize: () => Size } };

/**
 * The thumbnail size to ask desktopCapturer for. It takes one size for every screen and
 * fits each into it, so this is the largest display's native pixels; a smaller display's
 * frame may come back scaled up and is scaled back to its own pixels.
 */
export function captureSize(displays: readonly DisplayLike[]): Size {
  let width = 0;
  let height = 0;
  for (const display of displays) {
    const size = nativeSize(display.size, display.scaleFactor);
    width = Math.max(width, size.width);
    height = Math.max(height, size.height);
  }
  return { width, height };
}

const aspect = ({ width, height }: Size) => (height > 0 ? width / height : 0);

/**
 * Pairs each screen source with the display it shows. Windows and macOS name the display;
 * X11 and the Wayland portal may not, so an unnamed source takes the free display whose
 * shape is closest, the first one on a tie.
 */
export function pairSources<D extends DisplayLike, S extends SourceLike>(
  displays: readonly D[],
  sources: readonly S[],
): [D, S][] {
  const free = new Set(displays);
  const pairs: [D, S][] = [];
  const unnamed: S[] = [];
  for (const source of sources) {
    const display = displays.find((candidate) => String(candidate.id) === source.display_id);
    if (display && free.has(display)) {
      free.delete(display);
      pairs.push([display, source]);
    } else unnamed.push(source);
  }
  for (const source of unnamed) {
    const shape = aspect(source.thumbnail.getSize());
    let best: D | undefined;
    for (const display of free)
      if (!best || Math.abs(aspect(display.size) - shape) < Math.abs(aspect(best.size) - shape))
        best = display;
    if (!best) break;
    free.delete(best);
    pairs.push([best, source]);
  }
  return pairs;
}
