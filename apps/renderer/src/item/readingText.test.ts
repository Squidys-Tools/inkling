import { expect, test } from "bun:test";
import { readingParagraphs } from "./readingText.ts";

test("a note reads as its words: no Markdown markers and no second copy of its title", () => {
  const body = [
    "# Books to reread this fall",
    "",
    "Start with **Pilgrim at Tinker Creek**, then [Seeing Like a State](https://example.org).",
    "- [x] The Design of _Everyday_ Things",
    "> keep snake_case_names as written",
    "```",
    "const shelf = 3;",
    "```",
  ].join("\n");
  expect(readingParagraphs("Books to reread this fall", body, { markdown: true })).toEqual([
    "Start with Pilgrim at Tinker Creek, then Seeing Like a State.",
    "The Design of Everyday Things",
    "keep snake_case_names as written",
    "const shelf = 3;",
  ]);
});

test("an article's plain text keeps the characters Markdown would treat as markers", () => {
  expect(
    readingParagraphs("Arithmetic", "Arithmetic\n\n# of rows: 2 * 3 * 4\n  _not emphasis_  "),
  ).toEqual(["# of rows: 2 * 3 * 4", "_not emphasis_"]);
});

test("the title is dropped only when the text opens with it", () => {
  expect(readingParagraphs("Kyoto", "Kyoto in spring.\nKyoto")).toEqual([
    "Kyoto in spring.",
    "Kyoto",
  ]);
});

test("the text stops at the limit", () => {
  const text = ["a".repeat(30), "b".repeat(30), "c".repeat(30)].join("\n");
  expect(readingParagraphs("", text, { limit: 45 })).toEqual([
    "a".repeat(30),
    `${"b".repeat(15)}…`,
  ]);
});
