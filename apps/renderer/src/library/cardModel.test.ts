import type { LibraryCard } from "inkling-library-core";
import { describe, expect, it } from "bun:test";
import { assetUrl } from "./assets.ts";
import {
  cardView,
  formatDuration,
  MAX_MEDIA_ASPECT_RATIO,
  metaDate,
  MIN_MEDIA_ASPECT_RATIO,
  postParts,
  toCardView,
} from "./cardModel.ts";
import { scopeFromPath } from "./scope.ts";

const card = (fields: Partial<LibraryCard> = {}): LibraryCard => ({
  id: "item",
  kind: "image",
  title: "A title",
  description: null,
  sourceUrl: null,
  sourceLabel: null,
  localAssetPath: null,
  thumbnailPath: null,
  ocrText: "",
  createdAt: 0,
  updatedAt: 0,
  archived: false,
  metadata: {},
  hasArticleContent: false,
  ...fields,
});

describe("card views", () => {
  it.each([
    ["url", {}, "Article", "article"],
    ["embed", {}, "Video", "clip"],
    ["tweet", {}, "Post", "file"],
    ["recipe", {}, "Note", "note"],
    ["article", { sourceUrl: "https://youtu.be/dQw4w9WgXcQ" }, "Video", "video"],
    [
      "url",
      { metadata: { social: { provider: "x", postUrl: "https://x.com/a/status/1", postId: "1" } } },
      "Post",
      "post",
    ],
  ] as const)("shows a stored %s as its own kind", (kind, fields, shown, treatment) => {
    const view = toCardView(card({ kind, ...fields }));
    expect(view.kind).toBe(shown);
    expect(view.treatment).toBe(treatment);
  });

  const localDate = (value: string, year: boolean) =>
    new Date(value).toLocaleDateString(undefined, {
      month: "short",
      day: "numeric",
      ...(year && { year: "numeric" }),
    });
  it.each([
    ["2026-11-07T12:00:00Z", localDate("2026-11-07T12:00:00Z", false)],
    ["2025-06-07T12:00:00Z", localDate("2025-06-07T12:00:00Z", true)],
    ["not a date", undefined],
  ])("labels an X post published %s as %s", (publishedDate, label) => {
    const social = {
      provider: "x",
      postUrl: "https://x.com/a/status/1",
      postId: "1",
      publishedDate,
    };
    const now = Date.parse("2026-11-16T12:00:00Z");
    const view = toCardView(card({ kind: "url", metadata: { social } }), now);
    expect(view.post?.published).toBe(label);
  });

  it("links a post's entity spans by UTF-16 offset and leaves a bad span plain", () => {
    const body = "🌊 #tide at @mara";
    // The emoji is two UTF-16 units, so "#tide" starts at 3.
    expect(
      postParts(body, [
        { kind: "mention", start: 12, end: 17 },
        { kind: "hashtag", start: 3, end: 8 },
        { kind: "hashtag", start: 5, end: 10 },
        { kind: "url", start: 1, end: 2 },
        { kind: "url", start: 15, end: 40 },
      ]),
    ).toEqual([
      { text: "🌊 ", link: false },
      { text: "#tide", link: true },
      { text: " at ", link: false },
      { text: "@mara", link: true },
    ]);
  });

  it("draws only pictures the library holds, never X's own URLs", () => {
    const social = {
      provider: "x",
      postUrl: "https://x.com/a/status/1",
      postId: "1",
      avatarUrl: "https://pbs.twimg.com/profile_images/1/a.jpg",
      media: [
        { kind: "photo", url: "https://pbs.twimg.com/media/A", width: 4, height: 3 },
        { kind: "gif", url: "https://pbs.twimg.com/media/B", width: 1, height: 1, path: "/b.png" },
      ],
      linkCard: { url: "https://example.org/a", imageUrl: "https://pbs.twimg.com/c", large: true },
    };
    const post = toCardView(card({ kind: "url", metadata: { social } })).post;
    expect(post?.avatarUrl).toBeUndefined();
    expect(post?.media).toEqual([{ kind: "gif", url: "/b.png", ratio: 1 }]);
    expect(post?.linkCard).toMatchObject({ domain: "example.org", image: undefined });
  });

  it.each([
    [{ mediaWidth: 8000, mediaHeight: 5000 }, null, true],
    [{ mediaWidth: 8000, mediaHeight: 5001 }, null, false],
    [{ mediaWidth: 8000, mediaHeight: 5001 }, "/thumbnail.webp", true],
    // BMP and ICO have no size until their thumbnail, and are drawn as they always were.
    [{}, null, true],
  ] as const)("an image of %j with thumbnail %s draws: %s", (metadata, thumbnailPath, draws) => {
    const view = toCardView(
      card({ kind: "image", localAssetPath: "/original.jpg", thumbnailPath, metadata }),
    );
    expect(Boolean(view.image)).toBe(draws);
    expect(view.noPreview).toBe(!draws);
    expect(view.treatment).toBe("media");
  });

  it("uses a video link's poster until a thumbnail exists", () => {
    const view = toCardView(
      card({ kind: "url", sourceUrl: "https://www.youtube.com/watch?v=dQw4w9WgXcQ" }),
    );
    expect(view.image).toBe("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg");
    expect(view.media).toBe("video");
  });

  it("takes the image size from the remote image it shows", () => {
    const base = {
      kind: "article",
      metadata: {
        imageUrls: ["javascript:alert(1)", "https://example.com/a.jpg"],
        imageDimensions: [
          { url: "https://example.com/other.jpg", width: 10, height: 10 },
          { url: "https://example.com/a.jpg", width: 200, height: 100 },
        ],
      },
    };
    const view = toCardView(card(base));
    expect(view.image).toBe("https://example.com/a.jpg");
    expect(view.aspectRatio).toBe(2);
    // The library's copy of that image draws instead, at the same size.
    const kept = toCardView(
      card({ ...base, metadata: { ...base.metadata, leadImagePath: "/a.jpg" } }),
    );
    expect(kept.image).toBe("/a.jpg");
    expect(kept.aspectRatio).toBe(2);
  });

  it("offers file reveal only for an original local asset, regardless of card kind", () => {
    for (const kind of ["note", "quote", "article", "image", "file"]) {
      expect(toCardView(card({ kind })).hasLocalFile).toBe(false);
      expect(
        toCardView(card({ kind, thumbnailPath: "assets/items/item/thumbnail.webp" })).hasLocalFile,
      ).toBe(false);
      expect(
        toCardView(card({ kind, localAssetPath: "assets/items/item/original.jpg" })).hasLocalFile,
      ).toBe(true);
    }
  });

  it.each([
    [
      "note",
      "Kyoto, three days",
      "Kyoto, three days\n  Day 1 — east side",
      "",
      "Day 1 — east side",
    ],
    ["note", "Gate 23", "Gate 23", "", undefined],
    ["note", "Kyoto", "Kyotoist cafés", "", "Kyotoist cafés"],
    ["note", "", "call the landlord", "", "call the landlord"],
    ["pdf", "scan_0001.pdf", null, "  Page one\n\ntext ", "Page one text"],
    // Never the placeholder a card's description falls back to.
    ["file", "budget.xlsx", null, "", undefined],
  ] as const)(
    "a %s titled %j sets its excerpt from its own words",
    (kind, title, description, ocrText, excerpt) => {
      expect(toCardView(card({ kind, title, description, ocrText })).excerpt).toBe(excerpt);
    },
  );

  it.each([
    [{ sourceUrl: "https://www.example.com/a", sourceLabel: "www.example.com" }, "example.com"],
    [{ sourceUrl: "https://x.com/nasa/status/1", sourceLabel: "X" }, "x.com"],
    [{ sourceUrl: "file:///C:/Users/me/secret.png", sourceLabel: "image/png" }, ""],
    [{ sourceUrl: "C:\\Users\\me\\photo.jpg", sourceLabel: "Camera roll" }, "Camera roll"],
    [{ sourceLabel: "application/vnd.ms-excel" }, ""],
    [{ sourceLabel: "Screenshots" }, "Screenshots"],
    [{ sourceLabel: "Downloads" }, ""],
    [{ sourceLabel: " desktop " }, ""],
    [{ sourceLabel: "My Pictures" }, ""],
    [{ sourceLabel: "Documents" }, ""],
    [{ sourceLabel: "Downloads for the trip" }, "Downloads for the trip"],
    [{}, ""],
  ] as const)("names where %j came from without a local path or MIME type", (fields, origin) => {
    expect(toCardView(card(fields)).origin).toBe(origin);
  });

  it("labels a post's save date, as its header shows the date it was posted", () => {
    expect(metaDate({ date: "Dec 17", isXPost: false })).toBe("Dec 17");
    expect(metaDate({ date: "Dec 17", isXPost: true })).toBe("Saved Dec 17");
    expect(metaDate({ date: "Just now", isXPost: true })).toBe("Saved just now");
    expect(metaDate({ date: "Today", isXPost: true })).toBe("Saved today");
  });

  it("keeps only web links as links", () => {
    expect(toCardView(card({ sourceUrl: "file:///C:/secret.png" })).webUrl).toBeUndefined();
    expect(toCardView(card({ sourceUrl: "https://example.com" })).webUrl).toBe(
      "https://example.com/",
    );
  });
});

describe("card date labels", () => {
  const hour = 60 * 60 * 1000;
  const saved = card({ createdAt: 1_000 * hour });

  it("keeps a card's view until its label changes, then draws the new label", () => {
    const fresh = cardView(saved, 0, 1_000 * hour + 5 * 60 * 1000);
    expect(fresh.date).toBe("Just now");
    // The clock ticked for another card's label; this one still holds.
    expect(cardView(saved, 1, 1_000 * hour + 59 * 60 * 1000)).toBe(fresh);
    const later = cardView(saved, 2, 1_001 * hour);
    expect(later.date).toBe("Today");
    expect(cardView(saved, 3, 1_023 * hour)).toBe(later);
    expect(cardView(saved, 4, 1_024 * hour).date).not.toBe("Today");
  });
});

describe("asset urls", () => {
  it("serves only paths inside the library's assets folder", () => {
    const desktopAssets = "app://local/library-assets/";
    expect(assetUrl("assets/items/a b/photo.png", desktopAssets)).toBe(
      "app://local/library-assets/items/a%20b/photo.png",
    );
    expect(assetUrl("assets\\items\\a\\photo.png", desktopAssets)).toBe(
      "app://local/library-assets/items/a/photo.png",
    );
    // A browser paired with a computer's inkling loads them from that host.
    expect(assetUrl("assets/items/a/photo.png", "/library-assets/")).toBe(
      "/library-assets/items/a/photo.png",
    );
    for (const path of [
      "assets/items/a/../../library.sqlite3",
      "assets//items/a.png",
      "assets/C:/Users/me/photo.png",
      "/etc/passwd",
      "https://example.com/a.png",
    ])
      expect(assetUrl(path, desktopAssets)).toBeUndefined();
  });
});

describe("library routes", () => {
  it.each([
    ["/", { _tag: "Active" }],
    ["/trash", { _tag: "Archived" }],
    ["/archive", { _tag: "Archived" }],
    ["/space/a%20b", { _tag: "Space", spaceId: "a b" }],
    ["/item/x", null],
    ["/space/a/extra", null],
  ] as const)("%s shows %o", (path, scope) => {
    expect(scopeFromPath(path)).toEqual(scope);
  });
});

describe("media dimension clamping", () => {
  it("clamps extreme, invalid, or non-finite media dimensions and ratios cleanly", () => {
    const nonFinite = toCardView(
      card({
        kind: "image",
        metadata: {
          mediaWidth: Number.NaN,
          mediaHeight: Number.POSITIVE_INFINITY,
          mediaAspectRatio: Number.NEGATIVE_INFINITY,
        },
      }),
    );
    expect(Number.isFinite(nonFinite.aspectRatio)).toBe(true);
    expect(nonFinite.aspectRatio).toBeCloseTo(4 / 3, 5);

    const overflowRatio = toCardView(
      card({
        kind: "image",
        metadata: { mediaWidth: 1e308, mediaHeight: 1e-308 },
      }),
    );
    expect(Number.isFinite(overflowRatio.aspectRatio)).toBe(true);
    expect(overflowRatio.aspectRatio).toBeCloseTo(4 / 3, 5);

    const wide = toCardView(
      card({ kind: "image", metadata: { mediaWidth: 20000, mediaHeight: 100 } }),
    );
    expect(wide.aspectRatio).toBe(MAX_MEDIA_ASPECT_RATIO);

    const tall = toCardView(
      card({ kind: "image", metadata: { mediaWidth: 100, mediaHeight: 20000 } }),
    );
    expect(tall.aspectRatio).toBe(MIN_MEDIA_ASPECT_RATIO);

    const neg = toCardView(
      card({ kind: "image", metadata: { mediaWidth: -800, mediaHeight: 0 } }),
    );
    expect(neg.aspectRatio).toBeCloseTo(4 / 3, 5);

    expect(formatDuration(-10)).toBe("0:00");
    expect(formatDuration(Number.NaN)).toBe("0:00");
    expect(formatDuration(Number.POSITIVE_INFINITY)).toBe("0:00");
  });
});
