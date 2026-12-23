import { expect, test } from "bun:test";
import { captureSize, pairSources } from "./screen-frames.ts";

const display = (id: number, width: number, height: number, scaleFactor: number) => ({
  id,
  size: { width, height },
  scaleFactor,
});
const source = (display_id: string, width: number, height: number) => ({
  display_id,
  thumbnail: { getSize: () => ({ width, height }) },
});

// A 1512 × 982 Retina laptop beside a 2560 × 1440 monitor at 125%.
const laptop = display(1, 1512, 982, 2);
const monitor = display(2, 2048, 1152, 1.25);

test("frames are asked for at the largest display's native pixels", () => {
  expect(captureSize([laptop, monitor])).toEqual({ width: 3024, height: 1964 });
  expect(captureSize([display(3, 1366, 768, 1), monitor])).toEqual({ width: 2560, height: 1440 });
});

test("sources pair with displays by id, and unnamed ones by shape", () => {
  const named = [source("2", 2560, 1440), source("1", 3024, 1964)];
  expect(pairSources([laptop, monitor], named).map(([d, s]) => [d.id, s.display_id])).toEqual([
    [2, "2"],
    [1, "1"],
  ]);
  // X11 and the Wayland portal may leave the id empty.
  const unnamed = [source("", 3024, 1964), source("", 2560, 1440)];
  expect(pairSources([monitor, laptop], unnamed).map(([d]) => d.id)).toEqual([1, 2]);
  // Two alike displays keep their order; a source with no display left is dropped.
  const twin = display(3, 1512, 982, 2);
  expect(
    pairSources(
      [laptop, twin],
      [source("", 3024, 1964), source("", 3024, 1964), source("", 1, 1)],
    ).map(([d]) => d.id),
  ).toEqual([1, 3]);
});
