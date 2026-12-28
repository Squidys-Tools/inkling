import { describe, expect, test } from "bun:test";
import { pageChoices } from "./page.ts";

describe("extension pageChoices", () => {
  test("returns empty choices without throwing for non-HTTP tabs", () => {
    for (const url of [
      undefined,
      "",
      "about:blank",
      "chrome://extensions",
      "chrome-extension://abcdef/popup.html",
      "edge://settings/privacy",
      "file:///Users/alice/notes.md",
      "javascript:alert(1)",
      "https://user:pass@example.com/private",
    ]) {
      expect(pageChoices({ url, title: "Ignored" }, null)).toEqual([]);
    }
  });

  test("returns page and quote choices for valid HTTP(S) tabs", () => {
    const pageOnly = pageChoices(
      { url: "https://getinkling.dev/docs", title: "Inkling Docs" },
      null,
    );
    expect(pageOnly.map((choice) => choice.id)).toEqual(["page"]);

    const withSelection = pageChoices(
      { url: "https://getinkling.dev/docs", title: "Inkling Docs" },
      { selection: "Local-first personal library" },
    );
    expect(withSelection.map((choice) => choice.id)).toEqual(["quote", "page"]);
  });
});
