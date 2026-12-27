import type { Plugin } from "vite";

// The list, not /releases/latest: every build so far is a nightly, which GitHub marks as a
// prerelease, and /latest never answers with one.
const api = "https://api.github.com/repos/Squidys-Tools/inkling/releases?per_page=5";
const id = "virtual:latest-release";

type Asset = { name: string; browser_download_url: string; size: number };
type Release = {
  tag_name: string;
  html_url: string;
  published_at: string;
  draft: boolean;
  assets: Asset[];
};

// Installers by file type, as electron-builder names them in package.json's build block.
// Windows prefers the custom setup exe; older releases only have the plain NSIS one.
const kinds = {
  windows: [/^inkling-setup-.*\.exe$/u, /\.exe$/u],
  mac: [/-mac-arm64\.dmg$/u],
  appImage: [/\.AppImage$/u],
  deb: [/\.deb$/u],
};

async function lookUp() {
  const token = process.env.GITHUB_TOKEN;
  try {
    const response = await fetch(api, {
      headers: {
        Accept: "application/vnd.github+json",
        ...(token ? { Authorization: `Bearer ${token}` } : {}),
      },
    });
    // 404 means no release is published yet, which the fallback is for.
    if (response.status === 404) return null;
    if (!response.ok) throw new Error(`GitHub answered ${response.status}`);
    const release = ((await response.json()) as Release[]).find(
      (candidate) => !candidate.draft && candidate.assets.length > 0,
    );
    if (!release) return null;
    const find = (patterns: RegExp[]) => {
      for (const pattern of patterns) {
        const asset = release.assets.find((candidate) => pattern.test(candidate.name));
        if (asset) return asset;
      }
      return null;
    };
    const pick = (patterns: RegExp[]) => find(patterns)?.browser_download_url ?? null;
    const megabytes = (patterns: RegExp[]) => {
      const asset = find(patterns);
      return asset ? Math.round(asset.size / 1_000_000) : null;
    };
    return {
      version: release.tag_name.replace(/^v/u, ""),
      published: release.published_at,
      windows: pick(kinds.windows),
      mac: pick(kinds.mac),
      appImage: pick(kinds.appImage),
      deb: pick(kinds.deb),
      megabytes: {
        windows: megabytes(kinds.windows),
        mac: megabytes(kinds.mac),
        appImage: megabytes(kinds.appImage),
        deb: megabytes(kinds.deb),
      },
    };
  } catch (error) {
    // A rate limit or outage must not ship a production site whose buttons skip the installers.
    if (process.env.VERCEL_ENV === "production") throw error;
    console.warn(`No latest release to link installers from: ${String(error)}`);
    return null;
  }
}

/**
 * `virtual:latest-release`: the installers of the latest GitHub release, looked
 * up once per build, so a download button fetches the file instead of opening
 * a release page. Redeploy the site after publishing a release.
 */
export function latestRelease(): Plugin {
  let release: ReturnType<typeof lookUp> | undefined;
  return {
    name: "inkling-latest-release",
    resolveId: {
      filter: { id: /^virtual:latest-release$/u },
      handler: () => `\0${id}`,
    },
    load: {
      filter: { id: /^\0virtual:latest-release$/u },
      async handler() {
        release ??= lookUp();
        return `export default ${JSON.stringify(await release)};`;
      },
    },
  };
}
