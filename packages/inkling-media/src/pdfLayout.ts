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
  return Math.min(PDF_MAX_ZOOM, Math.max(PDF_MIN_ZOOM, value));
}

export function computeFitZoom(sizes: readonly PageSize[], viewportWidth: number): number {
  const widest = Math.max(0, ...sizes.map((size) => size.width));
  return widest > 0 && viewportWidth > 0
    ? clampPdfZoom((viewportWidth - PDF_PAD_X * 2) / widest)
    : 1;
}

export function computePageColumn(sizes: readonly PageSize[], scale: number): {
  heights: number[];
  tops: number[];
} {
  const heights = sizes.map((size) => Math.floor(size.height * scale));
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
  if (scrollTop <= 0) return 0;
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
  const wanted =
    height + PDF_PAD_TOP <= clientHeight ? top + height / 2 - clientHeight / 2 : top - PDF_PAD_TOP / 2;
  return Math.max(0, Math.min(scrollHeight - clientHeight, wanted));
}
