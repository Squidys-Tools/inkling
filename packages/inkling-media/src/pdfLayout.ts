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
  const widest = sizes.reduce(
    (max, size) => (Number.isFinite(size.width) && size.width > max ? size.width : max),
    0,
  );
  return widest > 0 ? clampPdfZoom((viewportWidth - PDF_PAD_X * 2) / widest) : 1;
}

export function computePageColumn(sizes: readonly PageSize[], scale: number): {
  heights: number[];
  tops: number[];
} {
  const safeScale = Number.isFinite(scale) && scale > 0 ? scale : 1;
  const heights = sizes.map((size) => {
    const safeHeight = Number.isFinite(size.height) && size.height > 0 ? size.height : 0;
    return Math.floor(safeHeight * safeScale);
  });
  const tops: number[] = [];
  heights.reduce((top, height, index) => {
    tops[index] = top;
    return top + height + PDF_PAGE_GAP;
  }, PDF_PAD_TOP);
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
  let index = 0;
  while (index + 1 < pageCount && tops[index + 1]! <= midLine) index++;
  return index;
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
