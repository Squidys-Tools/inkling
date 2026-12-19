import { expect, test } from "bun:test";
import { clipKind, clipLine } from "./quick-capture.ts";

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
