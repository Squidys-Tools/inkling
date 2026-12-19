import { expect, test } from "bun:test";
import { readingBlocks } from "./readingText.ts";

test("a note keeps its structure but not its Markdown markers or a second copy of its title", () => {
  const body = [
    "# Books to reread this fall",
    "",
    "Start with **Pilgrim at Tinker Creek**, then [Seeing Like a State](https://example.org).",
    "## On the shelf",
    "- [x] The Design of _Everyday_ Things",
    "",
    "- [ ] Pattern Language",
    "* plain item",
    "3. third",
    "4. fourth",
    "> keep snake_case_names as written",
    "---",
    "```",
    "const shelf = 2 * 3;",
    "```",
  ].join("\n");
  expect(readingBlocks("Books to reread this fall", body, { markdown: true })).toEqual({
    blocks: [
      { kind: "paragraph", text: "Start with Pilgrim at Tinker Creek, then Seeing Like a State." },
      { kind: "heading", text: "On the shelf" },
      {
        kind: "list",
        start: undefined,
        items: [
          { text: "The Design of Everyday Things", done: true },
          { text: "Pattern Language", done: false },
          { text: "plain item" },
        ],
      },
      { kind: "list", start: 3, items: [{ text: "third" }, { text: "fourth" }] },
      { kind: "quote", text: "keep snake_case_names as written" },
      { kind: "code", text: "const shelf = 2 * 3;" },
    ],
    truncated: false,
  });
});

test("an article's plain text keeps the characters Markdown would treat as markers", () => {
  expect(
    readingBlocks("Arithmetic", "Arithmetic\n\n# of rows: 2 * 3 * 4\n  - _not emphasis_  ").blocks,
  ).toEqual([
    { kind: "paragraph", text: "# of rows: 2 * 3 * 4" },
    { kind: "paragraph", text: "- _not emphasis_" },
  ]);
});

test("the title is dropped only when the text opens with it", () => {
  expect(readingBlocks("Kyoto", "Kyoto in spring.\nKyoto").blocks).toEqual([
    { kind: "paragraph", text: "Kyoto in spring." },
    { kind: "paragraph", text: "Kyoto" },
  ]);
});

test("the words stop at the limit, inside a list too, and say they were cut", () => {
  const text = ["a".repeat(30), "b".repeat(30), "c".repeat(30)].join("\n");
  expect(readingBlocks("", text, { limit: 45 })).toEqual({
    blocks: [
      { kind: "paragraph", text: "a".repeat(30) },
      { kind: "paragraph", text: `${"b".repeat(15)}…` },
    ],
    truncated: true,
  });
  const list = readingBlocks("", "- one\n- two\n- three", { markdown: true, limit: 6 });
  expect(list).toEqual({
    blocks: [{ kind: "list", start: undefined, items: [{ text: "one" }, { text: "two" }] }],
    truncated: true,
  });
  expect(readingBlocks("", "short", { limit: 5 }).truncated).toBe(false);
  expect(readingBlocks("", "Colour is the point", { limit: 14 }).blocks).toEqual([
    { kind: "paragraph", text: "Colour is the…" },
  ]);
});
