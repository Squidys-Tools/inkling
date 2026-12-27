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
