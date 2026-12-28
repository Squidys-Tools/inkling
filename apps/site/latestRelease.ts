import type { Plugin } from "vite";

export const DOWNLOAD_BASE_URL = "https://dl.getinkling.dev";
export const LATEST_MANIFEST_URL = `${DOWNLOAD_BASE_URL}/latest/manifest.json`;
export const NIGHTLY_MANIFEST_URL = `${DOWNLOAD_BASE_URL}/nightly/manifest.json`;
// The list, not /releases/latest: prereleases and nightlies are only returned by the list endpoint.
export const GITHUB_RELEASES_API =
  "https://api.github.com/repos/getinkling/inkling/releases?per_page=10";
const VIRTUAL_ID = "virtual:latest-release";
const STRIP_SLASHES_RE = /^\/+|\/+$/gu;
const LEADING_V_RE = /^v/u;

export type ReleaseChannelKey = "stable" | "beta";

export interface LatestReleaseInfo {
  version: string;
  tag: string;
  channel: "stable" | "nightly";
  published: string;
  windows: string | null;
  mac: string | null;
  appImage: string | null;
  deb: string | null;
  megabytes: {
    windows: number | null;
    mac: number | null;
    appImage: number | null;
    deb: number | null;
  };
}

export interface ReleaseChannelsInfo {
  stable: LatestReleaseInfo | null;
  beta: LatestReleaseInfo | null;
  defaultChannel: ReleaseChannelKey;
}

interface NormalizedAsset {
  name: string;
  size: number;
}

interface ManifestAsset {
  sha256?: string;
  size?: number;
  url?: string;
}

interface ReleaseManifest {
  version?: string;
  tag?: string;
  channel?: string;
  published_at?: string;
  assets?: Record<string, ManifestAsset>;
}

interface GitHubAsset {
  name: string;
  browser_download_url: string;
  size: number;
}

interface GitHubRelease {
  tag_name: string;
  html_url?: string;
  published_at: string;
  draft: boolean;
  prerelease?: boolean;
  assets: GitHubAsset[];
}

// Match Tauri installers first, then fall back to canonical release archives.
const ASSET_PATTERNS = {
  windows: [/^inkling-setup-.*\.exe$/iu, /\.exe$/iu, /^inkling-(?:[^/]+-)?windows-.*\.zip$/iu],
  mac: [/-mac-arm64\.dmg$/iu, /\.dmg$/iu, /^inkling-(?:[^/]+-)?macos-.*\.tar\.gz$/iu],
  appImage: [/\.AppImage$/u, /^inkling-(?:[^/]+-)?linux-.*\.tar\.gz$/iu],
  deb: [/\.deb$/u],
} as const;

type PlatformKey = keyof typeof ASSET_PATTERNS;
const PLATFORM_KEYS: readonly PlatformKey[] = ["windows", "mac", "appImage", "deb"];

/** Builds a versioned download URL routed through `https://dl.getinkling.dev/<tag>/<asset>`. */
export function buildReleaseAssetUrl(tag: string, assetName: string): string {
  const cleanTag = tag.trim().replace(STRIP_SLASHES_RE, "");
  const cleanAsset = assetName.trim().replace(STRIP_SLASHES_RE, "");
  return `${DOWNLOAD_BASE_URL}/${encodeURIComponent(cleanTag)}/${encodeURIComponent(cleanAsset)}`;
}

function assetMegabytes(asset: NormalizedAsset | null): number | null {
  return asset && asset.size > 0 ? Math.round(asset.size / 1_000_000) : null;
}

function summarizeRelease(
  tag: string,
  version: string,
  channel: "stable" | "nightly",
  published: string,
  assets: readonly NormalizedAsset[],
): LatestReleaseInfo | null {
  if (!tag || assets.length === 0) return null;

  const matched: Record<PlatformKey, NormalizedAsset | null> = {
    windows: null,
    mac: null,
    appImage: null,
    deb: null,
  };
  const bestPriority: Record<PlatformKey, number> = {
    windows: Infinity,
    mac: Infinity,
    appImage: Infinity,
    deb: Infinity,
  };
  let remainingBest = PLATFORM_KEYS.length;

  // Match all target platforms in a single pass, honoring each platform's pattern priority order.
  for (let i = 0; i < assets.length && remainingBest > 0; i++) {
    const candidate = assets[i]!;
    for (let k = 0; k < PLATFORM_KEYS.length; k++) {
      const key = PLATFORM_KEYS[k]!;
      const limit = bestPriority[key];
      if (limit === 0) continue;
      const patterns = ASSET_PATTERNS[key];
      const maxCheck = Math.min(limit, patterns.length);
      for (let p = 0; p < maxCheck; p++) {
        if (patterns[p]!.test(candidate.name)) {
          matched[key] = candidate;
          bestPriority[key] = p;
          if (p === 0) remainingBest -= 1;
          break;
        }
      }
    }
  }

  return {
    version: version.replace(LEADING_V_RE, ""),
    tag,
    channel,
    published,
    windows: matched.windows ? buildReleaseAssetUrl(tag, matched.windows.name) : null,
    mac: matched.mac ? buildReleaseAssetUrl(tag, matched.mac.name) : null,
    appImage: matched.appImage ? buildReleaseAssetUrl(tag, matched.appImage.name) : null,
    deb: matched.deb ? buildReleaseAssetUrl(tag, matched.deb.name) : null,
    megabytes: {
      windows: assetMegabytes(matched.windows),
      mac: assetMegabytes(matched.mac),
      appImage: assetMegabytes(matched.appImage),
      deb: assetMegabytes(matched.deb),
    },
  };
}

export function parseReleaseManifest(
  manifest: ReleaseManifest,
  forcedChannel?: "stable" | "nightly",
): LatestReleaseInfo | null {
  const tag = manifest.tag?.trim();
  if (!tag || !manifest.assets || typeof manifest.assets !== "object") return null;
  const assets: NormalizedAsset[] = Object.entries(manifest.assets).map(([name, meta]) => ({
    name,
    size: typeof meta?.size === "number" && Number.isFinite(meta.size) ? meta.size : 0,
  }));
  const channel: "stable" | "nightly" =
    forcedChannel ??
    (manifest.channel === "nightly" || tag.includes("nightly") || tag.includes("beta")
      ? "nightly"
      : "stable");
  return summarizeRelease(
    tag,
    manifest.version?.trim() || tag,
    channel,
    manifest.published_at ?? "",
    assets,
  );
}

function isBetaGitHubRelease(release: GitHubRelease): boolean {
  return (
    Boolean(release.prerelease) ||
    release.tag_name.includes("nightly") ||
    release.tag_name.includes("beta")
  );
}

export function parseGitHubReleases(releases: readonly GitHubRelease[]): LatestReleaseInfo | null {
  const release = releases.find((candidate) => !candidate.draft && candidate.assets.length > 0);
  if (!release) return null;
  const channel: "stable" | "nightly" = isBetaGitHubRelease(release) ? "nightly" : "stable";
  return summarizeRelease(
    release.tag_name,
    release.tag_name,
    channel,
    release.published_at,
    release.assets,
  );
}

export function parseGitHubReleaseChannels(releases: readonly GitHubRelease[]): {
  stable: LatestReleaseInfo | null;
  beta: LatestReleaseInfo | null;
} {
  let stable: LatestReleaseInfo | null = null;
  let beta: LatestReleaseInfo | null = null;

  for (const candidate of releases) {
    if (candidate.draft || candidate.assets.length === 0) continue;
    const isBeta = isBetaGitHubRelease(candidate);
    if (isBeta && !beta) {
      beta = summarizeRelease(
        candidate.tag_name,
        candidate.tag_name,
        "nightly",
        candidate.published_at,
        candidate.assets,
      );
    } else if (!isBeta && !stable) {
      stable = summarizeRelease(
        candidate.tag_name,
        candidate.tag_name,
        "stable",
        candidate.published_at,
        candidate.assets,
      );
    }
    if (stable && beta) break;
  }

  return { stable, beta };
}

async function fetchManifest(
  url: string,
  fetchImpl: typeof fetch,
  forcedChannel: "stable" | "nightly",
): Promise<LatestReleaseInfo | null> {
  const response = await fetchImpl(url, { headers: { Accept: "application/json" } });
  if (response.status === 404) return null;
  if (!response.ok) throw new Error(`${url} answered ${response.status}`);
  return parseReleaseManifest((await response.json()) as ReleaseManifest, forcedChannel);
}

/**
 * Resolves both Stable and Beta/Nightly channels at Vite build time (never in the browser):
 * - Stable: `dl.getinkling.dev/latest/manifest.json` -> GitHub non-prerelease fallback
 * - Beta: `dl.getinkling.dev/nightly/manifest.json` -> GitHub prerelease fallback
 */
export async function resolveReleaseChannels(
  fetchImpl: typeof fetch = fetch,
  options: { githubToken?: string; isProduction?: boolean } = {},
): Promise<ReleaseChannelsInfo> {
  const token = options.githubToken ?? process.env.GITHUB_TOKEN;
  const isProduction = options.isProduction ?? process.env.VERCEL_ENV === "production";
  const errors: unknown[] = [];

  let stable: LatestReleaseInfo | null = null;
  let beta: LatestReleaseInfo | null = null;

  try {
    stable = await fetchManifest(LATEST_MANIFEST_URL, fetchImpl, "stable");
  } catch (error) {
    errors.push(error);
  }

  try {
    beta = await fetchManifest(NIGHTLY_MANIFEST_URL, fetchImpl, "nightly");
  } catch (error) {
    errors.push(error);
  }

  if (!stable || !beta) {
    try {
      const response = await fetchImpl(GITHUB_RELEASES_API, {
        headers: {
          Accept: "application/vnd.github+json",
          ...(token ? { Authorization: `Bearer ${token}` } : {}),
        },
      });
      if (response.status !== 404) {
        if (!response.ok) throw new Error(`GitHub answered ${response.status}`);
        const fromGitHub = parseGitHubReleaseChannels((await response.json()) as GitHubRelease[]);
        stable ??= fromGitHub.stable;
        beta ??= fromGitHub.beta;
      }
    } catch (error) {
      errors.push(error);
      if (!stable && !beta) {
        if (isProduction) throw error;
        console.warn(
          `No release manifests available to link installers from: ${String(errors[errors.length - 1])}`,
        );
      }
    }
  }

  const defaultChannel: ReleaseChannelKey = stable ? "stable" : beta ? "beta" : "stable";
  return { stable, beta, defaultChannel };
}

/** Returns the default active release (Stable if available, otherwise Beta/Nightly). */
export async function resolveLatestRelease(
  fetchImpl: typeof fetch = fetch,
  options: { githubToken?: string; isProduction?: boolean } = {},
): Promise<LatestReleaseInfo | null> {
  const channels = await resolveReleaseChannels(fetchImpl, options);
  return channels[channels.defaultChannel] ?? channels.stable ?? channels.beta;
}

/**
 * `virtual:latest-release`: build-time Stable and Beta release channels resolved once
 * from `dl.getinkling.dev` (falling back to GitHub Releases), with zero runtime browser fetches.
 */
export function latestRelease(): Plugin {
  let moduleCode: Promise<string> | undefined;
  return {
    name: "inkling-latest-release",
    resolveId: {
      filter: { id: /^virtual:latest-release$/u },
      handler: () => `\0${VIRTUAL_ID}`,
    },
    load: {
      filter: { id: /^\0virtual:latest-release$/u },
      handler() {
        moduleCode ??= resolveReleaseChannels().then(
          (info) => `export default ${JSON.stringify(info)};`,
        );
        return moduleCode;
      },
    },
  };
}
