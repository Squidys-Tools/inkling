import { expect, test } from "bun:test";
import { embeddingText } from "./embedding-jobs.ts";

test("embedding text keeps the shared document inputs and markdown projection", () => {
  expect(
    embeddingText({
      title: "Reading list",
      description: "ignored description",
      body: "## Nomic\n\nA **local** snake_case model &amp; more.",
      bodyFormat: "md",
      note: "",
      ocrText: "Cover text",
      metadata: { text: "ignored metadata" },
    }),
  ).toBe("Reading list\n\nNomic A local snake_case model & more.\n\nCover text");
  // The user's note sits beside the title, ahead of anything extracted.
  expect(
    embeddingText({
      title: "IMG_2041.png",
      description: "",
      body: "",
      bodyFormat: "md",
      note: "  the cabin where we stayed in March  ",
      ocrText: "Check-in 3pm",
      metadata: { text: "Page text" },
    }),
  ).toBe("IMG_2041.png\n\nthe cabin where we stayed in March\n\nCheck-in 3pm\n\nPage text");
  for (const [metadata, expected] of [
    [{ text: "Article", extractedText: "Article" }, "Article"],
    [{ text: "Summary", extractedText: "Article" }, "Summary\n\nArticle"],
    [{ extractedText: "Article" }, "Article"],
    [{ text: "Article" }, "Article"],
    [{ text: "", extractedText: "" }, null],
    [
      {
        text: "Article",
        imported: { from: "Pocket", batch: "b", tags: ["cooking", "winter"], folder: ["Food"] },
      },
      "Article\n\ncooking, winter\n\nFood",
    ],
    [{ imported: { from: "Raindrop", batch: "b", note: "for the trip" } }, "for the trip"],
  ] as const) {
    expect(
      embeddingText({
        title: "",
        description: "",
        body: "",
        bodyFormat: "md",
        note: "",
        ocrText: "",
        metadata,
      }),
    ).toBe(expected);
  }
});
