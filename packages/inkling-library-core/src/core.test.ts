import { create } from "@bufbuild/protobuf";
import { describe, expect, test } from "bun:test";
import {
  ReleaseSummarySchema,
  UpdateChannel,
  UpdateSnapshotSchema,
  UpdateStatus,
} from "inkling-rpc";
import { channelLabel, deriveUpdatePrompt, ITEM_KINDS, instantSearchLimit } from "./index.ts";

describe("inkling-library-core", () => {
  test("preserves exact 9 item kinds and instant search cap", () => {
    expect(ITEM_KINDS.length).toBe(9);
    expect(instantSearchLimit).toBe(48);
  });

  test("maps GitHub Releases UpdateSnapshot into user-confirmed prompt actions", () => {
    const avail = create(UpdateSnapshotSchema, {
      currentVersion: "1.0.0",
      channel: UpdateChannel.STABLE,
      automaticChecks: true,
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
  });
});
