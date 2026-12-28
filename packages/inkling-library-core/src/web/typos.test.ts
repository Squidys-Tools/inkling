import { describe, expect, test } from "bun:test";
import { foldWord, nearestTerms, typoTolerance } from "./typos.ts";

describe("web/typos", () => {
  test("folds uppercase and accented Unicode words consistently", () => {
    expect(foldWord("Café")).toBe("cafe");
    expect(foldWord("RÉSUMÉ")).toBe("resume");
    expect(foldWord("e\u0301clair")).toBe("eclair");
  });

  test("computes tolerance on accented and uppercase inputs and rejects short/numeric words", () => {
    expect(typoTolerance("CAFÉ")).toEqual({ distance: 1, prefix: "ca", length: 4 });
    expect(typoTolerance("e\u0301clair")).toEqual({ distance: 1, prefix: "ec", length: 6 });
    expect(typoTolerance("JAVASCRIPT")).toEqual({ distance: 2, prefix: "ja", length: 10 });
    expect(typoTolerance("cat")).toBeNull();
    expect(typoTolerance("v2026")).toBeNull();
  });

  test("matches nearest terms case-insensitively and across diacritics", () => {
    const index = [
      { term: "resume", docs: 10 },
      { term: "resumes", docs: 4 },
      { term: "café", docs: 7 },
      { term: "javascript", docs: 12 },
    ];
    expect(nearestTerms("RÉSUMÈS", index)).toEqual(["resume"]);
    expect(nearestTerms("CAFEE", index)).toEqual(["café"]);
    expect(nearestTerms("JAVASCRITP", index)).toEqual(["javascript"]);
  });
});

describe("web/typos flat DP matching edge cases", () => {
  test("handles adjacent transpositions, long terms beyond initial scratch capacity, and limit ranking", () => {
    const longBase = "a".repeat(80) + "bcdef";
    const longTransposed = "a".repeat(80) + "cbdef";
    const longTwoEdits = "a".repeat(80) + "bcxyz";
    const index = [
      { term: longTwoEdits, docs: 50 },
      { term: longTransposed, docs: 10 },
      { term: "programing", docs: 2 },
      { term: "programming", docs: 20 },
      { term: "programmings", docs: 8 },
      { term: "programmable", docs: 5 },
    ];
    expect(nearestTerms(longBase, index)).toEqual([longTransposed]);
    expect(nearestTerms("progamming", index, 2)).toEqual(["programming"]);
  });
});
