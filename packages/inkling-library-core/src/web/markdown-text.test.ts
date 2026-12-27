import { describe, expect, test } from "bun:test";
import { markdownToPlainText } from "./markdown-text.ts";

describe("web/markdown-text", () => {
  test("returns empty string for empty, whitespace, and fence-only markdown", () => {
    expect(markdownToPlainText("")).toBe("");
    expect(markdownToPlainText("   \n\t\r\n  ")).toBe("");
    expect(markdownToPlainText("```\n```")).toBe("");
    expect(markdownToPlainText("```ts\n   \n```")).toBe("");
    expect(markdownToPlainText("```rust")).toBe("");
  });

  test("extracts readable plain text from headings, links, lists, and code blocks", () => {
    const input = "# Title\n\nRead [Inkling](https://getinkling.dev) &amp; `code_var`.\n\n```ts\nconst x = 1;\n```";
    expect(markdownToPlainText(input)).toBe("Title Read Inkling & code_var. const x = 1;");
  });
});
