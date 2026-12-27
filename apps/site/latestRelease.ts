import type { Plugin } from "vite";

export const DOWNLOAD_BASE_URL = "https://dl.getinkling.dev";
export const LATEST_MANIFEST_URL = `${DOWNLOAD_BASE_URL}/latest/manifest.json`;
export const NIGHTLY_MANIFEST_URL = `${DOWNLOAD_BASE_URL}/nightly/manifest.json`;
// The list, not /releases/latest: prereleases and nightlies are only returned by the list endpoint.
export const GITHUB_RELEASES_API =
  "https://api.github.com/repos/Squidys-Tools/inkling/releases?per_page=5";
const VIRTUAL_ID = "virtual:latest-release";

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
};

/** Builds a versioned download URL routed through `https://dl.getinkling.dev/<tag>/<asset>`. */
export function buildReleaseAssetUrl(tag: string, assetName: string): string {
  const cleanTag = tag.trim().replace(/^\/+|\/+$/gu, "");
  const cleanAsset = assetName.trim().replace(/^\/+|\/+$/gu, "");
  return `${DOWNLOAD_BASE_URL}/${encodeURIComponent(cleanTag)}/${encodeURIComponent(cleanAsset)}`;
}

function summarizeRelease(
  tag: string,
  version: string,
  channel: "stable" | "nightly",
  published: string,
  assets: readonly NormalizedAsset[],
): LatestReleaseInfo | null {
  if (!tag || assets.length === 0) return null;

  const find = (patterns: RegExp[]) => {
    for (const pattern of patterns) {
      const asset = assets.find((candidate) => pattern.test(candidate.name));
      if (asset) return asset;
    }
    return null;
  };
  const pickUrl = (patterns: RegExp[]) => {
    const asset = find(patterns);
    return asset ? buildReleaseAssetUrl(tag, asset.name) : null;
  };
  const megabytes = (patterns: RegExp[]) => {
    const asset = find(patterns);
    return asset && asset.size > 0 ? Math.round(asset.size / 1_000_000) : null;
  };

  return {
    version: version.replace(/^v/u, ""),
    tag,
    channel,
    published,
    windows: pickUrl(ASSET_PATTERNS.windows),
    mac: pickUrl(ASSET_PATTERNS.mac),
    appImage: pickUrl(ASSET_PATTERNS.appImage),
    deb: pickUrl(ASSET_PATTERNS.deb),
    megabytes: {
      windows: megabytes(ASSET_PATTERNS.windows),
      mac: megabytes(ASSET_PATTERNS.mac),
      appImage: megabytes(ASSET_PATTERNS.appImage),
      deb: megabytes(ASSET_PATTERNS.deb),
    },
  };
}

export function parseReleaseManifest(manifest: ReleaseManifest): LatestReleaseInfo | null {
  const tag = manifest.tag?.trim();
  if (!tag || !manifest.assets || typeof manifest.assets !== "object") return null;
  const assets: NormalizedAsset[] = Object.entries(manifest.assets).map(([name, meta]) => ({
    name,
    size: typeof meta?.size === "number" && Number.isFinite(meta.size) ? meta.size : 0,
  }));
  const channel: "stable" | "nightly" =
    manifest.channel === "nightly" || tag.includes("nightly") ? "nightly" : "stable";
  return summarizeRelease(
    tag,
    manifest.version?.trim() || tag,
    channel,
    manifest.published_at ?? "",
    assets,
  );
}

export function parseGitHubReleases(releases: readonly GitHubRelease[]): LatestReleaseInfo | null {
  const release = releases.find((candidate) => !candidate.draft && candidate.assets.length > 0);
  if (!release) return null;
  const channel: "stable" | "nightly" =
    release.prerelease || release.tag_name.includes("nightly") ? "nightly" : "stable";
  return summarizeRelease(
    release.tag_name,
    release.tag_name,
    channel,
    release.published_at,
    release.assets.map((asset) => ({ name: asset.name, size: asset.size })),
  );
}

async function fetchManifest(
  url: string,
  fetchImpl: typeof fetch,
): Promise<LatestReleaseInfo | null> {
  const response = await fetchImpl(url, { headers: { Accept: "application/json" } });
  if (response.status === 404) return null;
  if (!response.ok) throw new Error(`${url} answered ${response.status}`);
  return parseReleaseManifest((await response.json()) as ReleaseManifest);
}

export async function resolveLatestRelease(
  fetchImpl: typeof fetch = fetch,
  options: { githubToken?: string; isProduction?: boolean } = {},
): Promise<LatestReleaseInfo | null> {
  const token = options.githubToken ?? process.env.GITHUB_TOKEN;
  const isProduction = options.isProduction ?? process.env.VERCEL_ENV === "production";
  const errors: unknown[] = [];

  for (const manifestUrl of [LATEST_MANIFEST_URL, NIGHTLY_MANIFEST_URL]) {
    try {
      const fromManifest = await fetchManifest(manifestUrl, fetchImpl);
      if (fromManifest) return fromManifest;
    } catch (error) {
      errors.push(error);
    }
  }

  try {
    const response = await fetchImpl(GITHUB_RELEASES_API, {
      headers: {
        Accept: "application/vnd.github+json",
        ...(token ? { Authorization: `Bearer ${token}` } : {}),
      },
    });
    // 404 means no release is published yet, which the fallback is for.
    if (response.status === 404) return null;
    if (!response.ok) throw new Error(`GitHub answered ${response.status}`);
    return parseGitHubReleases((await response.json()) as GitHubRelease[]);
  } catch (error) {
    errors.push(error);
    // A rate limit or outage must not ship a production site whose buttons skip the installers.
    if (isProduction) throw error;
    console.warn(`No latest release to link installers from: ${String(errors[errors.length - 1])}`);
    return null;
  }
}

/**
 * `virtual:latest-release`: the installers of the latest release from `dl.getinkling.dev`
 * (falling back to `/nightly/manifest.json` and GitHub Releases), looked up once per build,
 * so a download button fetches the file instead of opening a release page.
 */
export function latestRelease(): Plugin {
  let release: ReturnType<typeof resolveLatestRelease> | undefined;
  return {
    name: "inkling-latest-release",
    resolveId: {
      filter: { id: /^virtual:latest-release$/u },
      handler: () => `\0${VIRTUAL_ID}`,
    },
    load: {
      filter: { id: /^\0virtual:latest-release$/u },
      async handler() {
        release ??= resolveLatestRelease();
        return `export default ${JSON.stringify(await release)};`;
      },
    },
  };
}
