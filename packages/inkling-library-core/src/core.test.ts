import { create } from "@bufbuild/protobuf";
import { describe, expect, test } from "bun:test";
import {
  ReleaseSummarySchema,
  UpdateChannel,
  UpdateSnapshotSchema,
  UpdateStatus,
} from "inkling-rpc";
import {
  buildDownloadUrl,
  channelDisplayLabel,
  channelLabel,
  deriveUpdatePrompt,
  hasSearchableQuery,
  ITEM_KINDS,
  instantSearchLimit,
  normalizeSearchQuery,
  tokenizeSearchQuery,
} from "./index.ts";

describe("inkling-library-core", () => {
  test("preserves exact 9 item kinds and instant search cap", () => {
    expect(ITEM_KINDS.length).toBe(9);
    expect(instantSearchLimit).toBe(48);
  });

  test("maps GitHub Releases UpdateSnapshot into user-confirmed prompt actions", () => {
    const avail = create(UpdateSnapshotSchema, {
      currentVersion: "1.0.0",
      channel: UpdateChannel.STABLE,
      automaticUpdates: true,
      status: UpdateStatus.AVAILABLE,
      release: create(ReleaseSummarySchema, {
        version: "1.2.0",
        tagName: "v1.2.0",
        notes: "Faster Rust backend",
        assetName: "Inkling-1.2.0-arm64.dmg",
        assetSize: 12_000_000n,
      }),
    });
    expect(deriveUpdatePrompt(avail)).toEqual({
      kind: "offer-download",
      version: "1.2.0",
      notes: "Faster Rust backend",
      assetSize: 12_000_000n,
    });

    const downloading = create(UpdateSnapshotSchema, {
      status: UpdateStatus.DOWNLOADING,
      downloadedBytes: 500n,
      totalBytes: 1000n,
      release: create(ReleaseSummarySchema, { version: "1.2.0" }),
    });
    expect(deriveUpdatePrompt(downloading)).toEqual({
      kind: "downloading",
      version: "1.2.0",
      percent: 50,
    });

    expect(channelLabel(UpdateChannel.NIGHTLY)).toBe("nightly");
    expect(channelLabel(UpdateChannel.STABLE)).toBe("stable");
    expect(channelLabel(UpdateChannel.UNSPECIFIED)).toBe("stable");
    expect(channelDisplayLabel(UpdateChannel.NIGHTLY)).toBe("Nightly");
    expect(channelDisplayLabel(UpdateChannel.STABLE)).toBe("Stable");
  });

  test("builds versioned dl.getinkling.dev download URLs and rejects empty segments", () => {
    expect(buildDownloadUrl("v0.2.0", "inkling-macos-aarch64.tar.gz")).toBe(
      "https://dl.getinkling.dev/v0.2.0/inkling-macos-aarch64.tar.gz",
    );
    expect(buildDownloadUrl(" /nightly/ ", " /Inkling Setup.exe ")).toBe(
      "https://dl.getinkling.dev/nightly/Inkling%20Setup.exe",
    );
    expect(() => buildDownloadUrl("", "asset.dmg")).toThrow();
    expect(() => buildDownloadUrl("v0.2.0", "   ")).toThrow();
  });

  test("handles empty and punctuation-only queries cleanly in search helpers", () => {
    for (const blank of ["", "   ", "\t\n  ", "...", "???!!!", '--- () [] ""', "— · /"]) {
      expect(normalizeSearchQuery(blank)).toBe("");
      expect(tokenizeSearchQuery(blank)).toEqual([]);
      expect(hasSearchableQuery(blank)).toBe(false);
    }

    expect(normalizeSearchQuery("  cobalt   porcelain!  ")).toBe("cobalt porcelain!");
    expect(tokenizeSearchQuery("  Cobalt, porcelain-vase (2026)! ")).toEqual([
      "cobalt",
      "porcelain-vase",
      "2026",
    ]);
    expect(hasSearchableQuery("rust")).toBe(true);
    expect(hasSearchableQuery("42")).toBe(true);
  });
});

describe("search query normalization and tokenization", () => {
  test("tokenizes mixed-case, punctuated, and Unicode queries without redundant passes", () => {
    expect(hasSearchableQuery("")).toBe(false);
    expect(hasSearchableQuery("   ---   ")).toBe(false);
    expect(hasSearchableQuery("  Café  ")).toBe(true);

    expect(normalizeSearchQuery("  Hello\t\n  World!  ")).toBe("Hello World!");
    expect(normalizeSearchQuery("!!!")).toBe("");

    expect(tokenizeSearchQuery("  Design-System's   Élan_2026!! ")).toEqual([
      "design-system's",
      "élan_2026",
    ]);
    expect(tokenizeSearchQuery("   ...  ")).toEqual([]);
  });
});
