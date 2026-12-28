import { describe, expect, test } from "bun:test";
import {
  clampPdfZoom,
  computeFitZoom,
  computePageColumn,
  computePageJumpTop,
  PDF_MAX_ZOOM,
  PDF_MIN_ZOOM,
  PDF_PAD_TOP,
  PDF_PAGE_GAP,
  resolveVisiblePageIndex,
} from "./pdfLayout.ts";

describe("pdfLayout", () => {
  test("clamps zoom within min and max bounds", () => {
    expect(clampPdfZoom(0.1)).toBe(PDF_MIN_ZOOM);
    expect(clampPdfZoom(1.5)).toBe(1.5);
    expect(clampPdfZoom(9)).toBe(PDF_MAX_ZOOM);
  });

  test("fits to the widest page in mixed-orientation documents", () => {
    const pages = [
      { width: 600, height: 800 },
      { width: 1000, height: 600 },
    ];
    expect(computeFitZoom(pages, 1064)).toBeCloseTo(1, 5);
    expect(computeFitZoom([], 1000)).toBe(1);
  });

  test("computes cumulative page tops and scaled heights", () => {
    const { heights, tops } = computePageColumn(
      [
        { width: 600, height: 800 },
        { width: 600, height: 400 },
      ],
      0.5,
    );
    expect(heights).toEqual([400, 200]);
    expect(tops).toEqual([PDF_PAD_TOP, PDF_PAD_TOP + 400 + PDF_PAGE_GAP]);
  });

  test("resolves active page index at top, middle, and bottom", () => {
    const tops = [24, 442, 860];
    expect(resolveVisiblePageIndex(tops, 0, 500, 1400)).toBe(0);
    expect(resolveVisiblePageIndex(tops, 300, 500, 1400)).toBe(1);
    expect(resolveVisiblePageIndex(tops, 900, 500, 1400)).toBe(2);
  });

  test("centers short pages and aligns tall pages near top", () => {
    expect(computePageJumpTop(400, 300, 800, 2000)).toBe(150);
    expect(computePageJumpTop(400, 1000, 800, 2000)).toBe(400 - PDF_PAD_TOP / 2);
  });

  test("guards NaN, Infinity, negative zoom/widths, and zero-height pages safely", () => {
    expect(clampPdfZoom(Number.NaN)).toBe(1);
    expect(clampPdfZoom(Number.POSITIVE_INFINITY)).toBe(1);
    expect(clampPdfZoom(Number.NEGATIVE_INFINITY)).toBe(1);
    expect(clampPdfZoom(-5)).toBe(PDF_MIN_ZOOM);

    expect(computeFitZoom([{ width: 600, height: 800 }], Number.NaN)).toBe(1);
    expect(computeFitZoom([{ width: 600, height: 800 }], -400)).toBe(1);
    expect(computeFitZoom([{ width: Number.NaN, height: 800 }], 1000)).toBe(1);

    const { heights, tops } = computePageColumn(
      [
        { width: 600, height: 0 },
        { width: 600, height: -200 },
        { width: 600, height: Number.NaN },
        { width: 600, height: 500 },
      ],
      Number.NaN,
    );
    expect(heights).toEqual([0, 0, 0, 500]);
    expect(tops).toEqual([
      PDF_PAD_TOP,
      PDF_PAD_TOP + PDF_PAGE_GAP,
      PDF_PAD_TOP + PDF_PAGE_GAP * 2,
      PDF_PAD_TOP + PDF_PAGE_GAP * 3,
    ]);
    expect(computePageJumpTop(Number.NaN, 300, 800, 2000)).toBe(0);
    expect(resolveVisiblePageIndex(tops, Number.NaN, 500, 1400)).toBe(0);
  });

  test("guards negative scrollTop, empty page arrays, and non-positive viewport dimensions", () => {
    expect(resolveVisiblePageIndex([], 0, 500, 1000)).toBe(0);
    expect(resolveVisiblePageIndex([], 300, 500, 1000)).toBe(0);
    expect(resolveVisiblePageIndex([], -100, 500, 1000)).toBe(0);

    const tops = [24, 442, 860];
    expect(resolveVisiblePageIndex(tops, -1, 500, 1400)).toBe(0);
    expect(resolveVisiblePageIndex(tops, -250, 500, 1400)).toBe(0);
    expect(resolveVisiblePageIndex(tops, Number.NEGATIVE_INFINITY, 500, 1400)).toBe(0);
    expect(resolveVisiblePageIndex(tops, 100, 0, 1400)).toBe(0);
    expect(resolveVisiblePageIndex(tops, 100, -50, 1400)).toBe(0);
    expect(resolveVisiblePageIndex(tops, 100, 500, 0)).toBe(0);
    expect(resolveVisiblePageIndex(tops, 100, 500, -100)).toBe(0);
  });
});

describe("pdfLayout binary search parity", () => {
  test("matches linear scan across 5,000 pages, exact boundaries, and duplicate tops", () => {
    const pages = Array.from({ length: 5_000 }, (_, i) => ({
      width: 600,
      height: 700 + (i % 5) * 40,
    }));
    const { heights, tops } = computePageColumn(pages, 1);
    const scrollHeight = tops[tops.length - 1]! + heights[heights.length - 1]! + PDF_PAD_TOP;
    const clientHeight = 800;

    const linearReference = (scrollTop: number) => {
      if (scrollTop + clientHeight >= scrollHeight - 1) return tops.length - 1;
      const midLine = scrollTop + clientHeight / 2;
      let idx = 0;
      while (idx + 1 < tops.length && tops[idx + 1]! <= midLine) idx++;
      return idx;
    };

    for (const pageIdx of [0, 1, 2, 500, 2_499, 2_500, 4_998, 4_999]) {
      const boundaryTop = tops[pageIdx]! - clientHeight / 2;
      for (const delta of [-1, 0, 1]) {
        const scrollTop = Math.max(1, boundaryTop + delta);
        expect(resolveVisiblePageIndex(tops, scrollTop, clientHeight, scrollHeight)).toBe(
          linearReference(scrollTop),
        );
      }
    }

    // Duplicate tops must resolve to the rightmost index whose top <= midLine.
    const dupTops = [24, 100, 100, 100, 500];
    expect(resolveVisiblePageIndex(dupTops, 50, 100, 2_000)).toBe(3);
    expect(resolveVisiblePageIndex(dupTops, 49, 100, 2_000)).toBe(0);
    expect(resolveVisiblePageIndex([24], 50, 100, 500)).toBe(0);
  });
});
