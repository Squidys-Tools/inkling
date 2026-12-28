export type PageSize = { width: number; height: number };

export const PDF_MIN_ZOOM = 0.5;
export const PDF_MAX_ZOOM = 3;
export const PDF_ZOOM_STEP = 0.25;
// Page column layout in CSS pixels; `computePageColumn` depends on these matching the styles.
export const PDF_PAD_TOP = 24;
export const PDF_PAD_X = 32;
export const PDF_PAGE_GAP = 18;
export const PDF_THUMB_WIDTH = 40;
export const PDF_RING_INSET = 4;

export function clampPdfZoom(value: number): number {
  if (!Number.isFinite(value)) return 1;
  return Math.min(PDF_MAX_ZOOM, Math.max(PDF_MIN_ZOOM, value));
}

export function computeFitZoom(sizes: readonly PageSize[], viewportWidth: number): number {
  if (!Number.isFinite(viewportWidth) || viewportWidth <= 0) return 1;
  let widest = 0;
  for (let i = 0; i < sizes.length; i++) {
    const width = sizes[i]!.width;
    if (Number.isFinite(width) && width > widest) widest = width;
  }
  return widest > 0 ? clampPdfZoom((viewportWidth - PDF_PAD_X * 2) / widest) : 1;
}

export function computePageColumn(
  sizes: readonly PageSize[],
  scale: number,
): {
  heights: number[];
  tops: number[];
} {
  const safeScale = Number.isFinite(scale) && scale > 0 ? scale : 1;
  const count = sizes.length;
  const heights = new Array<number>(count);
  const tops = new Array<number>(count);
  let top = PDF_PAD_TOP;
  for (let i = 0; i < count; i++) {
    const rawHeight = sizes[i]!.height;
    const safeHeight = Number.isFinite(rawHeight) && rawHeight > 0 ? rawHeight : 0;
    const scaledHeight = Math.floor(safeHeight * safeScale);
    heights[i] = scaledHeight;
    tops[i] = top;
    top += scaledHeight + PDF_PAGE_GAP;
  }
  return { heights, tops };
}

export function resolveVisiblePageIndex(
  tops: readonly number[],
  scrollTop: number,
  clientHeight: number,
  scrollHeight: number,
): number {
  const pageCount = tops.length;
  if (pageCount === 0) return 0;
  if (!Number.isFinite(scrollTop) || scrollTop <= 0) return 0;
  if (
    !Number.isFinite(clientHeight) ||
    !Number.isFinite(scrollHeight) ||
    clientHeight <= 0 ||
    scrollHeight <= 0
  ) {
    return 0;
  }
  if (scrollTop + clientHeight >= scrollHeight - 1) return pageCount - 1;
  const midLine = scrollTop + clientHeight / 2;

  // `tops` is monotonically non-decreasing; binary-search the last index with `tops[i] <= midLine`.
  let low = 0;
  let high = pageCount - 1;
  while (low < high) {
    const mid = (low + high + 1) >>> 1;
    if (tops[mid]! <= midLine) {
      low = mid;
    } else {
      high = mid - 1;
    }
  }
  return low;
}

export function computePageJumpTop(
  top: number,
  height: number,
  clientHeight: number,
  scrollHeight: number,
): number {
  if (
    !Number.isFinite(top) ||
    !Number.isFinite(height) ||
    !Number.isFinite(clientHeight) ||
    !Number.isFinite(scrollHeight)
  ) {
    return 0;
  }
  const safeHeight = Math.max(0, height);
  const wanted =
    safeHeight + PDF_PAD_TOP <= clientHeight
      ? top + safeHeight / 2 - clientHeight / 2
      : top - PDF_PAD_TOP / 2;
  const maxScroll = Math.max(0, scrollHeight - clientHeight);
  return Math.max(0, Math.min(maxScroll, wanted));
}
