import { expect, test } from "bun:test";
import { readingParagraphs } from "./reading.ts";

test("reading text drops the title line and markdown markers but keeps the words", () => {
  const body = [
    "# Books to reread this fall",
    "",
    "Start with **Pilgrim at Tinker Creek**, then [Seeing Like a State](https://example.org).",
    "- [x] The Design of _Everyday_ Things",
    "> keep snake_case_names and 2 * 3 * 4 as written",
  ].join("\n");
  expect(readingParagraphs("Books to reread this fall", body)).toEqual([
    "Start with Pilgrim at Tinker Creek, then Seeing Like a State.",
    "The Design of Everyday Things",
    "keep snake_case_names and 2 * 3 * 4 as written",
  ]);
});

test("reading text stops at the limit", () => {
  const paragraphs = readingParagraphs(
    "",
    ["a".repeat(30), "b".repeat(30), "c".repeat(30)].join("\n"),
    45,
  );
  expect(paragraphs).toEqual(["a".repeat(30), `${"b".repeat(15)}…`]);
});
