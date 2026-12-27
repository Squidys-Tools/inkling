// An image's fingerprint is the mean gray of each cell of a FINGERPRINT_EDGE square grid, with the
// mean color of each cell of a coarser grid beside it. A 64-bit hash cannot tell two screenshots
// of one window apart, so near-identical means every cell is within FINGERPRINT_TOLERANCE: a
// re-encode or a resize to half stays under it, a word added to a 1440p screenshot does not.
export const FINGERPRINT_EDGE = 64;
export const FINGERPRINT_TOLERANCE = 12;
export const COARSE_EDGE = 8;

export type ImageFingerprint = { fingerprint: Uint8Array; coarse: Uint8Array };

// Exact means, not a resampling filter: filters differ by scale and clip their overshoot at sharp
// edges, so an image and its resized copy would disagree by more than the tolerance.
function cellMeans(pixels: Uint8Array, width: number, height: number, channels: number) {
  // Which cells each source column or row covers, and by how much, as flat typed arrays: this
  // loop runs once per pixel of a photo, so it allocates nothing.
  const spans = (length: number) => {
    const scale = FINGERPRINT_EDGE / length;
    const offsets = new Int32Array(length + 1);
    const cells: number[] = [];
    const weights: number[] = [];
    for (let index = 0; index < length; index += 1) {
      const start = index * scale;
      const end = start + scale;
      for (let cell = Math.floor(start); cell < end && cell < FINGERPRINT_EDGE; cell += 1) {
        cells.push(cell);
        weights.push((Math.min(end, cell + 1) - Math.max(start, cell)) / scale);
      }
      offsets[index + 1] = cells.length;
    }
    return { offsets, cells: Int32Array.from(cells), weights: Float64Array.from(weights) };
  };
  const [red, green, blue] = channels >= 3 ? [0, 1, 2] : [0, 0, 0];
  const columns = spans(width);
  const row = new Float64Array(FINGERPRINT_EDGE * 3);
  const means = new Float64Array(FINGERPRINT_EDGE * FINGERPRINT_EDGE * 3);
  const rows = spans(height);
  const area = (width / FINGERPRINT_EDGE) * (height / FINGERPRINT_EDGE);
  for (let y = 0; y < height; y += 1) {
    row.fill(0);
    for (let x = 0; x < width;) {
      const first = columns.offsets[x];
      let pixel = (y * width + x) * channels;
      // Most columns of a photo lie wholly inside one cell, with a weight of 1: each run of
      // them is added up as whole numbers, which is more than twice as fast.
      if (columns.offsets[x + 1] === first + 1) {
        const cell = columns.cells[first];
        let redSum = 0;
        let greenSum = 0;
        let blueSum = 0;
        do {
          redSum += pixels[pixel + red];
          greenSum += pixels[pixel + green];
          blueSum += pixels[pixel + blue];
          pixel += channels;
          x += 1;
        } while (
          x < width &&
          columns.offsets[x + 1] === columns.offsets[x] + 1 &&
          columns.cells[columns.offsets[x]] === cell
        );
        row[cell * 3] += redSum;
        row[cell * 3 + 1] += greenSum;
        row[cell * 3 + 2] += blueSum;
        continue;
      }
      for (let part = first; part < columns.offsets[x + 1]; part += 1) {
        const at = columns.cells[part] * 3;
        const weight = columns.weights[part];
        row[at] += pixels[pixel + red] * weight;
        row[at + 1] += pixels[pixel + green] * weight;
        row[at + 2] += pixels[pixel + blue] * weight;
      }
      x += 1;
    }
    for (let part = rows.offsets[y]; part < rows.offsets[y + 1]; part += 1) {
      const at = rows.cells[part] * FINGERPRINT_EDGE * 3;
      const weight = rows.weights[part] / area;
      for (let index = 0; index < row.length; index += 1) means[at + index] += row[index] * weight;
    }
  }
  return means;
}

/** `pixels` are rows of `channels` bytes each, red, green and blue first, or gray first. */
export function fingerprintPixels(
  pixels: Uint8Array,
  width: number,
  height: number,
  channels: number,
): ImageFingerprint {
  const means = cellMeans(pixels, width, height, channels);
  const fingerprint = new Uint8Array(FINGERPRINT_EDGE * FINGERPRINT_EDGE);
  for (let cell = 0; cell < fingerprint.length; cell += 1)
    fingerprint[cell] = Math.round(
      0.299 * means[cell * 3] + 0.587 * means[cell * 3 + 1] + 0.114 * means[cell * 3 + 2],
    );
  const block = FINGERPRINT_EDGE / COARSE_EDGE;
  const sums = new Float64Array(COARSE_EDGE * COARSE_EDGE * 3);
  for (let y = 0; y < FINGERPRINT_EDGE; y += 1)
    for (let x = 0; x < FINGERPRINT_EDGE; x += 1) {
      const coarseCell = Math.floor(y / block) * COARSE_EDGE + Math.floor(x / block);
      for (let band = 0; band < 3; band += 1)
        sums[coarseCell * 3 + band] += means[(y * FINGERPRINT_EDGE + x) * 3 + band];
    }
  const coarse = Uint8Array.from(sums, (sum) => Math.round(sum / (block * block)));
  return { fingerprint, coarse };
}

const largestDifference = (left: Uint8Array, right: Uint8Array) => {
  if (left.length !== right.length) return Number.POSITIVE_INFINITY;
  let largest = 0;
  for (let index = 0; index < left.length; index += 1)
    largest = Math.max(largest, Math.abs(left[index] - right[index]));
  return largest;
};

// Capture compares the colors first: they rule out most images before their gray grids are read,
// and keep apart a recolored or grayscale copy, which the gray grid alone would match.
export const coarselyAlike = (left: Uint8Array, right: Uint8Array) =>
  largestDifference(left, right) <= FINGERPRINT_TOLERANCE + 1;

export const nearIdenticalImages = (left: ImageFingerprint, right: ImageFingerprint) =>
  coarselyAlike(left.coarse, right.coarse) &&
  largestDifference(left.fingerprint, right.fingerprint) <= FINGERPRINT_TOLERANCE;
