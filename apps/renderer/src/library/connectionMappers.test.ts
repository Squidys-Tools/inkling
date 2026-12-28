import { describe, expect, test } from "bun:test";
import { mapCard, mapDetail, parseJsonObject } from "./connectionMappers.ts";

describe("connectionMappers metadata JSON handling", () => {
  test("returns an empty object for malformed, non-object, or blank JSON metadata strings", () => {
    for (const raw of [
      undefined,
      "",
      "   ",
      "{not valid json",
      "[1, 2, 3]",
      "null",
      "42",
      "true",
      '"plain-string"',
    ]) {
      expect(parseJsonObject(raw)).toEqual({});
    }

    expect(parseJsonObject('  {"mediaWidth": 800, "tags": ["rust"]}  ')).toEqual({
      mediaWidth: 800,
      tags: ["rust"],
    });
  });

  test("maps cards and item details cleanly when metadataJson is malformed or an array", () => {
    const pbCard = {
      id: "card-1",
      kind: "article",
      title: "Corrupt meta",
      palette: [],
      ocrText: "",
      metadataJson: "{truncated",
      createdAt: 1000n,
      updatedAt: 2000n,
      archived: false,
      hasArticleContent: false,
    } as unknown as Parameters<typeof mapCard>[0];
    expect(mapCard(pbCard).metadata).toEqual({});

    const pbDetail = {
      id: "detail-1",
      kind: "note",
      title: "Array meta",
      palette: [],
      ocrText: "",
      body: "hello",
      bodyFormat: "markdown",
      note: "",
      metadataJson: '["not", "an", "object"]',
      createdAt: 1000n,
      updatedAt: 2000n,
      archived: false,
    } as unknown as Parameters<typeof mapDetail>[0];
    expect(mapDetail(pbDetail).metadata).toEqual({});
  });
});
