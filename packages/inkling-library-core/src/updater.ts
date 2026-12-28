import {
  UpdateChannel,
  UpdateStatus,
  type ReleaseSummary,
  type UpdateSnapshot,
} from "inkling-rpc";

export const DOWNLOAD_BASE_URL = "https://dl.getinkling.dev";

export type UpdatePromptAction =
  | { kind: "none" }
  | { kind: "offer-download"; version: string; notes: string; assetSize: bigint }
  | { kind: "downloading"; version: string; percent: number }
  | { kind: "ready-to-install"; version: string; stagedPath: string }
  | { kind: "error"; message: string };

/**
 * Pure UI view-model mapping a `DesktopService.UpdateSnapshot` into the
 * "Do you want to update?" banner / Settings panel action without side effects.
 */
export function deriveUpdatePrompt(snapshot: UpdateSnapshot | undefined): UpdatePromptAction {
  if (!snapshot) return { kind: "none" };
  switch (snapshot.status) {
    case UpdateStatus.AVAILABLE: {
      const release: ReleaseSummary | undefined = snapshot.release;
      if (!release) return { kind: "none" };
      return {
        kind: "offer-download",
        version: release.version,
        notes: release.notes,
        assetSize: release.assetSize,
      };
    }
    case UpdateStatus.DOWNLOADING: {
      const version = snapshot.release?.version ?? "";
      const total = Number(snapshot.totalBytes);
      const done = Number(snapshot.downloadedBytes);
      const percent =
        total > 0 && Number.isFinite(done) && Number.isFinite(total)
          ? Math.max(0, Math.min(100, Math.round((done / total) * 100)))
          : 0;
      return { kind: "downloading", version, percent };
    }
    case UpdateStatus.READY: {
      const version = snapshot.release?.version ?? "";
      const stagedPath = snapshot.stagedPath ?? "";
      if (!stagedPath) return { kind: "none" };
      return { kind: "ready-to-install", version, stagedPath };
    }
    case UpdateStatus.ERROR:
      return { kind: "error", message: snapshot.errorMessage ?? "Update check failed" };
    default:
      return { kind: "none" };
  }
}

export function channelLabel(channel: UpdateChannel): "stable" | "nightly" {
  switch (channel) {
    case UpdateChannel.NIGHTLY:
      return "nightly";
    case UpdateChannel.STABLE:
    case UpdateChannel.UNSPECIFIED:
    default:
      return "stable";
  }
}

export function channelDisplayLabel(channel: UpdateChannel): "Stable" | "Nightly" {
  return channelLabel(channel) === "nightly" ? "Nightly" : "Stable";
}

/** Builds a versioned release asset URL hosted on `https://dl.getinkling.dev`. */
export function buildDownloadUrl(tag: string, asset: string): string {
  const cleanTag = tag.trim().replace(/^\/+|\/+$/gu, "");
  const cleanAsset = asset.trim().replace(/^\/+|\/+$/gu, "");
  if (!cleanTag || !cleanAsset) {
    throw new RangeError("tag and asset must be non-empty");
  }
  return `${DOWNLOAD_BASE_URL}/${encodeURIComponent(cleanTag)}/${encodeURIComponent(cleanAsset)}`;
}
