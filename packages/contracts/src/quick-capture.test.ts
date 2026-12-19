import { expect, test } from "bun:test";
import { clipKind, clipLine, linkLine } from "./quick-capture.ts";

test("a clipboard address is a link, other text is text, and text wins over a picture", () => {
  expect(clipKind({ text: "  https://example.com/a?b=1 \n", hasImage: false })).toBe("link");
  expect(clipKind({ text: "example.com/article", hasImage: false })).toBe("link");
  expect(clipKind({ text: "see example.com/article", hasImage: false })).toBe("text");
  // Office apps copy a picture of the cells or words beside the text itself.
  expect(clipKind({ text: "Quarterly notes", hasImage: true })).toBe("text");
  expect(clipKind({ text: " \n\t", hasImage: true })).toBe("image");
  expect(clipKind({ text: "", hasImage: false })).toBe("empty");
});

test("the clip line is one line, cut without splitting a character", () => {
  expect(clipLine("first\n\n  second\tthird ")).toBe("first second third");
  const cut = clipLine(`${"a".repeat(8)}😀😀😀`, 10);
  expect(cut).toBe(`${"a".repeat(8)}😀…`);
  expect(clipLine("short", 10)).toBe("short");
});

test("a long link is cut in the middle, keeping its host and its end", () => {
  expect(linkLine("https://www.example.com/a/b", 64)).toBe("example.com/a/b");
  const long = `https://example.com/${"section/".repeat(10)}the-article-name`;
  const cut = linkLine(long, 40);
  expect(cut).toBe("example.com/…on/section/the-article-name");
  expect(Array.from(cut)).toHaveLength(40);
  // A host that leaves no room for an end is cut at the end like any line.
  const host = `${"sub.".repeat(12)}example.com`;
  expect(linkLine(`https://${host}/page`, 40)).toBe(`${host.slice(0, 39)}…`);
});
