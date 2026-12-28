import { describe, expect, test } from "bun:test";
import { parseChangelog } from "./recentHistory.ts";

describe("parseChangelog", () => {
  test("parses stable release sections grouped by version and ignores prereleases", () => {
    const md = [
      "# Changelog",
      "",
      "## Unreleased",
      "- **New**: Draft item that should not appear",
      "",
      "## 0.3.0-nightly.1",
      "- **Fixed**: Nightly item that should not appear",
      "",
      "## 0.2.0",
      "- **New**: Rebuilt inkling from the ground up.",
      "",
      "## v0.1.0",
      "- Initial release.",
    ].join("\n");

    expect(parseChangelog(md)).toEqual([
      {
        version: "0.2.0",
        items: [{ kind: "New", text: "Rebuilt inkling from the ground up." }],
      },
      {
        version: "0.1.0",
        items: [{ kind: "New", text: "Initial release." }],
      },
    ]);
  });

  test("handles empty or whitespace-only changelogs cleanly", () => {
    expect(parseChangelog("")).toEqual([]);
    expect(parseChangelog("   \r\n\n")).toEqual([]);
  });
});
