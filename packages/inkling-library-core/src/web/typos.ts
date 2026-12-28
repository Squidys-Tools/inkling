// Typo tolerance for search words, shared by the library's FTS search and the web preview.

const COMBINING_MARKS_RE = /\p{M}/gu;
const LETTERS_ONLY_RE = /^\p{L}+$/u;

// Reusable flat typed buffers eliminate per-candidate and per-row array allocations
// during Damerau-Levenshtein matching over FTS term lists.
let dpCapacity = 64;
let dpBefore = new Uint16Array(dpCapacity);
let dpPrev = new Uint16Array(dpCapacity);
let dpCurr = new Uint16Array(dpCapacity);
let leftBuf = new Uint32Array(dpCapacity);
let rightBuf = new Uint32Array(dpCapacity);

function ensureDpCapacity(needed: number): void {
  if (needed <= dpCapacity) return;
  let next = dpCapacity;
  while (next < needed) next *= 2;
  dpCapacity = next;
  dpBefore = new Uint16Array(next);
  dpPrev = new Uint16Array(next);
  dpCurr = new Uint16Array(next);
  leftBuf = new Uint32Array(next);
  rightBuf = new Uint32Array(next);
}

function writeCodePoints(text: string, target: Uint32Array): number {
  let count = 0;
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i);
    if (code >= 0xd800 && code <= 0xdbff && i + 1 < text.length) {
      const next = text.charCodeAt(i + 1);
      if (next >= 0xdc00 && next <= 0xdfff) {
        target[count++] = ((code - 0xd800) << 10) + (next - 0xdc00) + 0x10000;
        i++;
        continue;
      }
    }
    target[count++] = code;
  }
  return count;
}

/** A query word folded the way the index folds its words: lowercase, without diacritics. */
export const foldWord = (word: string) =>
  word.toLowerCase().normalize("NFD").replace(COMBINING_MARKS_RE, "");

/** How a word may be misspelled: up to `distance` edits after its first two letters, which
 *  bound the index scan. Short words and words with digits or symbols are never corrected. */
export function typoTolerance(word: string) {
  const folded = foldWord(word.trim());
  if (!LETTERS_ONLY_RE.test(folded)) return null;
  ensureDpCapacity(folded.length + 1);
  const length = writeCodePoints(folded, leftBuf);
  if (length < 4) return null;
  const prefix = String.fromCodePoint(leftBuf[0]!, leftBuf[1]!);
  return {
    distance: length < 8 ? 1 : 2,
    prefix,
    length,
  };
}

/** Edit distance with adjacent swaps counted as one edit, or `max + 1` once it is larger. */
function editDistanceFromCodes(aLen: number, bLen: number, max: number): number {
  if (Math.abs(aLen - bLen) > max) return max + 1;
  let before = dpBefore;
  let previous = dpPrev;
  let current = dpCurr;

  for (let j = 0; j <= bLen; j++) {
    before[j] = 0;
    previous[j] = j;
  }

  for (let i = 1; i <= aLen; i++) {
    current[0] = i;
    let best = i;
    const aCur = leftBuf[i - 1]!;
    const aPrev = i > 1 ? leftBuf[i - 2]! : 0;
    for (let j = 1; j <= bLen; j++) {
      const bCur = rightBuf[j - 1]!;
      const cost = aCur === bCur ? 0 : 1;
      const del = previous[j]! + 1;
      const ins = current[j - 1]! + 1;
      const sub = previous[j - 1]! + cost;
      let value = del < ins ? (del < sub ? del : sub) : ins < sub ? ins : sub;
      if (i > 1 && j > 1 && aCur === rightBuf[j - 2]! && aPrev === bCur) {
        const swap = before[j - 2]! + 1;
        if (swap < value) value = swap;
      }
      current[j] = value;
      if (value < best) best = value;
    }
    if (best > max) return max + 1;
    const rotated = before;
    before = previous;
    previous = current;
    current = rotated;
  }

  const result = previous[bLen]!;
  return result <= max ? result : max + 1;
}

/** The indexed words nearest a word the index lacks: only the closest distance found, the
 *  most widely used first, at most three, so a typo widens a search without flooding it. */
export function nearestTerms(
  word: string,
  terms: Iterable<{ term: string; docs: number }>,
  limit = 3,
) {
  const foldedWord = foldWord(word.trim());
  const tolerance = typoTolerance(foldedWord);
  if (!tolerance) return [];
  ensureDpCapacity(foldedWord.length + 1);
  const wordLen = writeCodePoints(foldedWord, leftBuf);
  let nearest = tolerance.distance;
  let found: Array<{ term: string; docs: number }> = [];
  for (const candidate of terms) {
    const foldedCandidate = foldWord(candidate.term);
    if (foldedCandidate === foldedWord || !foldedCandidate.startsWith(tolerance.prefix)) continue;
    if (foldedCandidate.length + 1 > dpCapacity) {
      ensureDpCapacity(foldedCandidate.length + 1);
      writeCodePoints(foldedWord, leftBuf);
    }
    const candLen = writeCodePoints(foldedCandidate, rightBuf);
    const distance = editDistanceFromCodes(wordLen, candLen, nearest);
    if (distance > nearest) continue;
    if (distance < nearest) [nearest, found] = [distance, []];
    found.push(candidate);
  }
  return found
    .sort((left, right) => right.docs - left.docs || (left.term < right.term ? -1 : 1))
    .slice(0, limit)
    .map((candidate) => candidate.term);
}
