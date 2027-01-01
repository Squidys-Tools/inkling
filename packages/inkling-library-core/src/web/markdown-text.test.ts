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
    const input =
      "# Title\n\nRead [Inkling](https://getinkling.dev) &amp; `code_var`.\n\n```ts\nconst x = 1;\n```";
    expect(markdownToPlainText(input)).toBe("Title Read Inkling & code_var. const x = 1;");
  });
});

describe("web/markdown-text combined pass edge cases", () => {
  test("preserves intraword underscores, autolinks, block boundaries, and nested emphasis", () => {
    expect(markdownToPlainText("é_foo_é and _italic_ and __bold__ and ___both___")).toBe(
      "é_foo_é and italic and bold and both",
    );
    expect(
      markdownToPlainText(
        "foo<br>bar <em>baz</em> <!-- hidden --> <https://a.test> <a@b.co> 1 < 2",
      ),
    ).toBe("foo bar baz https://a.test a@b.co 1 < 2");
    expect(
      markdownToPlainText("> - [x] Done with ![alt](img.png) and ![](empty.png) ~~old~~ **new**"),
    ).toBe("Done with alt and old new");
  });
});
