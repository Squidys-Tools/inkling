import { expect, test } from "bun:test";
import { regionBetween, regionPixels, releaseChoice } from "./screenshot.ts";

test("a drag spans the same region whichever way it went", () => {
  const expected = { x: 10, y: 20, width: 30, height: 40 };
  for (const [from, to] of [
    [
      { x: 10, y: 20 },
      { x: 40, y: 60 },
    ],
    [
      { x: 40, y: 60 },
      { x: 10, y: 20 },
    ],
    [
      { x: 40, y: 20 },
      { x: 10, y: 60 },
    ],
    [
      { x: 10, y: 60 },
      { x: 40, y: 20 },
    ],
  ])
    expect(regionBetween(from, to)).toEqual(expected);
});

test("a click or a sliver saves nothing; only a real drag saves its region", () => {
  const at = { x: 500, y: 300 };
  expect(releaseChoice(at, at)).toBeNull();
  expect(releaseChoice(at, { x: 502, y: 303 })).toBeNull();
  // A long thin drag is still a slip of the hand, not an area.
  expect(releaseChoice(at, { x: 900, y: 302 })).toBeNull();
  expect(releaseChoice(at, { x: 500, y: 700 })).toBeNull();
  expect(releaseChoice({ x: 504, y: 304 }, at)).toEqual({
    kind: "region",
    region: { x: 500, y: 300, width: 4, height: 4 },
  });
});

test("a region maps to the frame's pixels at each display's scale", () => {
  const region = { x: 100, y: 50, width: 200, height: 100 };
  expect(
    regionPixels(region, { width: 1920, height: 1080 }, { width: 1920, height: 1080 }),
  ).toEqual(region);
  // A Retina display: two pixels a point.
  expect(regionPixels(region, { width: 1512, height: 982 }, { width: 3024, height: 1964 })).toEqual(
    {
      x: 200,
      y: 100,
      width: 400,
      height: 200,
    },
  );
  // 125% on Windows: 2560 × 1440 pixels are 2048 × 1152 DIPs; edges round on their own.
  expect(
    regionPixels(
      { x: 10.4, y: 3, width: 101, height: 7 },
      { width: 2048, height: 1152 },
      { width: 2560, height: 1440 },
    ),
  ).toEqual({ x: 13, y: 4, width: 126, height: 9 });
  // A negative region, as a backwards drag reports before normalising, is the same area.
  expect(
    regionPixels(
      { x: 300, y: 150, width: -200, height: -100 },
      { width: 1512, height: 982 },
      { width: 3024, height: 1964 },
    ),
  ).toEqual({ x: 200, y: 100, width: 400, height: 200 });
});

test("a region is clamped to the display, and nothing left is null", () => {
  const view = { width: 1000, height: 500 };
  const image = { width: 2000, height: 1000 };
  expect(regionPixels({ x: -50, y: -20, width: 150, height: 120 }, view, image)).toEqual({
    x: 0,
    y: 0,
    width: 200,
    height: 200,
  });
  expect(regionPixels({ x: 900, y: 400, width: 500, height: 500 }, view, image)).toEqual({
    x: 1800,
    y: 800,
    width: 200,
    height: 200,
  });
  expect(regionPixels({ x: 1200, y: 0, width: 50, height: 50 }, view, image)).toBeNull();
  expect(regionPixels({ x: 10, y: 10, width: 0, height: 50 }, view, image)).toBeNull();
  expect(regionPixels({ x: Number.NaN, y: 0, width: 5, height: 5 }, view, image)).toBeNull();
  expect(
    regionPixels({ x: 0, y: 0, width: 5, height: 5 }, { width: 0, height: 0 }, image),
  ).toBeNull();
});
