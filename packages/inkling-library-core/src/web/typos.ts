// Typo tolerance for search words, shared by the library's FTS search and the web preview.

/** A query word folded the way the index folds its words: lowercase, without diacritics. */
export const foldWord = (word: string) =>
  word.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");

/** How a word may be misspelled: up to `distance` edits after its first two letters, which
 *  bound the index scan. Short words and words with digits or symbols are never corrected. */
export function typoTolerance(word: string) {
  const folded = foldWord(word.trim());
  if (!/^\p{L}+$/u.test(folded)) return null;
  const letters = [...folded];
  if (letters.length < 4) return null;
  return {
    distance: letters.length < 8 ? 1 : 2,
    prefix: letters.slice(0, 2).join(""),
    length: letters.length,
  };
}

/** Edit distance with adjacent swaps counted as one edit, or `max + 1` once it is larger. */
function editDistance(left: string, right: string, max: number) {
  const a = [...left];
  const b = [...right];
  if (Math.abs(a.length - b.length) > max) return max + 1;
  let before = new Array<number>(b.length + 1).fill(0);
  let previous = Array.from({ length: b.length + 1 }, (_, index) => index);
  for (let i = 1; i <= a.length; i += 1) {
    const current = [i];
    let best = i;
    for (let j = 1; j <= b.length; j += 1) {
      const cost = a[i - 1] === b[j - 1] ? 0 : 1;
      let value = Math.min(
        (previous[j] ?? max) + 1,
        (current[j - 1] ?? max) + 1,
        (previous[j - 1] ?? max) + cost,
      );
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1])
        value = Math.min(value, (before[j - 2] ?? max) + 1);
      current[j] = value;
      best = Math.min(best, value);
    }
    if (best > max) return max + 1;
    before = previous;
    previous = current;
  }
  return Math.min(previous[b.length] ?? max + 1, max + 1);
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
  let nearest = tolerance.distance;
  let found: Array<{ term: string; docs: number }> = [];
  for (const candidate of terms) {
    const foldedCandidate = foldWord(candidate.term);
    if (foldedCandidate === foldedWord || !foldedCandidate.startsWith(tolerance.prefix)) continue;
    const distance = editDistance(foldedWord, foldedCandidate, nearest);
    if (distance > nearest) continue;
    if (distance < nearest) [nearest, found] = [distance, []];
    found.push(candidate);
  }
  return found
    .sort((left, right) => right.docs - left.docs || (left.term < right.term ? -1 : 1))
    .slice(0, limit)
    .map((candidate) => candidate.term);
}
