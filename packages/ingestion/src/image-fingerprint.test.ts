import { expect, test } from "bun:test";
import { FINGERPRINT_EDGE, fingerprintPixels, nearIdenticalImages } from "./image-fingerprint.ts";

// Rounding a mean can land a unit apart, so equal pictures agree to within one.
const largestGap = (left: Uint8Array, right: Uint8Array) =>
  Math.max(...left.map((value, index) => Math.abs(value - right[index])));

// Red and green ramps with a constant blue, three bytes a pixel.
const gradient = (width: number, height: number) =>
  Uint8Array.from({ length: width * height * 3 }, (_, index) => {
    const pixel = Math.floor(index / 3);
    const band = index % 3;
    if (band === 2) return 90;
    return band === 0
      ? Math.round(((pixel % width) / width) * 255)
      : Math.round((Math.floor(pixel / width) / height) * 255);
  });

test("a fingerprint is the exact mean of each cell, whatever the image's size", () => {
  const small = gradient(128, 96);
  // Every pixel repeated as a 3 by 3 block: the same picture, three times the size.
  const large = Uint8Array.from({ length: 384 * 288 * 3 }, (_, index) => {
    const pixel = Math.floor(index / 3);
    const x = Math.floor((pixel % 384) / 3);
    const y = Math.floor(Math.floor(pixel / 384) / 3);
    return small[(y * 128 + x) * 3 + (index % 3)];
  });
  const [three, one] = [
    fingerprintPixels(large, 384, 288, 3),
    fingerprintPixels(small, 128, 96, 3),
  ];
  expect(largestGap(three.fingerprint, one.fingerprint)).toBeLessThanOrEqual(1);
  expect(largestGap(three.coarse, one.coarse)).toBeLessThanOrEqual(1);
  // A width and height that are no multiple of the grid: some pixels straddle two cells.
  const odd = gradient(100, 75);
  const { fingerprint } = fingerprintPixels(odd, 100, 75, 3);
  for (let row = 0; row < FINGERPRINT_EDGE; row += 1)
    for (let column = 0; column < FINGERPRINT_EDGE; column += 1) {
      // The cell's mean, taken over every source pixel split into 64 by 64 equal parts.
      let sum = 0;
      for (let y = row * 75; y < (row + 1) * 75; y += 1)
        for (let x = column * 100; x < (column + 1) * 100; x += 1) {
          const at = (Math.floor(y / 64) * 100 + Math.floor(x / 64)) * 3;
          sum += 0.299 * odd[at] + 0.587 * odd[at + 1] + 0.114 * odd[at + 2];
        }
      const gap = Math.abs(fingerprint[row * FINGERPRINT_EDGE + column] - sum / (75 * 100));
      expect(gap).toBeLessThan(0.51);
    }
  // Smaller than the grid, and gray with an alpha channel beside it.
  const tiny = fingerprintPixels(Uint8Array.from([10, 255, 250, 255]), 2, 1, 2);
  expect(tiny.fingerprint.length).toBe(FINGERPRINT_EDGE * FINGERPRINT_EDGE);
  expect([tiny.fingerprint[0], tiny.fingerprint[FINGERPRINT_EDGE - 1]]).toEqual([10, 250]);
});

test("near-identical allows small changes in every cell, not a larger one in any or new colors", () => {
  const pixels = gradient(640, 480);
  const original = fingerprintPixels(pixels, 640, 480, 3);
  const noisy = pixels.map((value, index) => Math.min(255, value + (index % 11)));
  const marked = Uint8Array.from(pixels);
  for (let y = 200; y < 210; y += 1)
    for (let x = 300; x < 310; x += 1) marked.fill(0, (y * 640 + x) * 3, (y * 640 + x) * 3 + 3);
  // A grayscale copy: the same grays, so only the colors tell it apart.
  const gray = pixels.map((_, index) => {
    const pixel = index - (index % 3);
    return Math.round(
      0.299 * pixels[pixel] + 0.587 * pixels[pixel + 1] + 0.114 * pixels[pixel + 2],
    );
  });
  expect(nearIdenticalImages(original, fingerprintPixels(noisy, 640, 480, 3))).toBe(true);
  expect(nearIdenticalImages(original, fingerprintPixels(marked, 640, 480, 3))).toBe(false);
  expect(nearIdenticalImages(original, fingerprintPixels(gray, 640, 480, 3))).toBe(false);
  expect(
    largestGap(fingerprintPixels(gray, 640, 480, 3).fingerprint, original.fingerprint),
  ).toBeLessThanOrEqual(1);
});
