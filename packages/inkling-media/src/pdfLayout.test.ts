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
});
