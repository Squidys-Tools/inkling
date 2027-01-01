import { describe, expect, test } from "bun:test";
import {
  buildReleaseAssetUrl,
  GITHUB_RELEASES_API,
  LATEST_MANIFEST_URL,
  NIGHTLY_MANIFEST_URL,
  resolveLatestRelease,
  resolveReleaseChannels,
} from "./latestRelease.ts";

describe("latestRelease", () => {
  test("builds versioned dl.getinkling.dev asset URLs", () => {
    expect(buildReleaseAssetUrl("v0.1.1", "Inkling_0.1.1_aarch64.dmg")).toBe(
      "https://dl.getinkling.dev/v0.1.1/Inkling_0.1.1_aarch64.dmg",
    );
    expect(buildReleaseAssetUrl("/nightly/", "/inkling-linux-x86_64.tar.gz")).toBe(
      "https://dl.getinkling.dev/nightly/inkling-linux-x86_64.tar.gz",
    );
  });

  test("resolves both Stable and Beta manifests cleanly without calling GitHub", async () => {
    const requested: string[] = [];
    const mockFetch = (async (input) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      requested.push(url);
      if (url === LATEST_MANIFEST_URL) {
        return new Response(
          JSON.stringify({
            version: "0.2.0",
            tag: "v0.2.0",
            channel: "stable",
            published_at: "2026-12-27T12:00:00Z",
            assets: {
              "inkling-setup-0.2.0-x64.exe": { size: 42_000_000 },
              "Inkling-0.2.0-mac-arm64.dmg": { size: 38_000_000 },
              "Inkling-0.2.0.AppImage": { size: 51_000_000 },
              "inkling_0.2.0_amd64.deb": { size: 31_000_000 },
            },
          }),
          { status: 200, headers: { "content-type": "application/json" } },
        );
      }
      if (url === NIGHTLY_MANIFEST_URL) {
        return new Response(
          JSON.stringify({
            version: "0.2.1-beta.1",
            tag: "nightly",
            channel: "nightly",
            published_at: "2026-12-28T01:00:00Z",
            assets: {
              "inkling-macos-aarch64.tar.gz": { size: 25_000_000 },
              "inkling-linux-x86_64.tar.gz": { size: 29_000_000 },
              "inkling-windows-x86_64.zip": { size: 27_000_000 },
            },
          }),
          { status: 200, headers: { "content-type": "application/json" } },
        );
      }
      return new Response(null, { status: 404 });
    }) as typeof fetch;

    const channels = await resolveReleaseChannels(mockFetch, { isProduction: false });
    expect(requested).toEqual([LATEST_MANIFEST_URL, NIGHTLY_MANIFEST_URL]);
    expect(channels.defaultChannel).toBe("stable");
    expect(channels.stable).toEqual({
      version: "0.2.0",
      tag: "v0.2.0",
      channel: "stable",
      published: "2026-12-27T12:00:00Z",
      windows: "https://dl.getinkling.dev/v0.2.0/inkling-setup-0.2.0-x64.exe",
      mac: "https://dl.getinkling.dev/v0.2.0/Inkling-0.2.0-mac-arm64.dmg",
      appImage: "https://dl.getinkling.dev/v0.2.0/Inkling-0.2.0.AppImage",
      deb: "https://dl.getinkling.dev/v0.2.0/inkling_0.2.0_amd64.deb",
      megabytes: { windows: 42, mac: 38, appImage: 51, deb: 31 },
    });
    expect(channels.beta?.channel).toBe("nightly");
    expect(channels.beta?.mac).toBe(
      "https://dl.getinkling.dev/nightly/inkling-macos-aarch64.tar.gz",
    );
  });

  test("defaults to beta channel when only /nightly/manifest.json is published", async () => {
    const requested: string[] = [];
    const mockFetch = (async (input) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      requested.push(url);
      if (url === NIGHTLY_MANIFEST_URL) {
        return new Response(
          JSON.stringify({
            version: "0.1.1",
            tag: "nightly",
            channel: "nightly",
            published_at: "2026-12-27T05:00:00Z",
            assets: {
              "inkling-macos-aarch64.tar.gz": { size: 25_000_000 },
              "inkling-linux-x86_64.tar.gz": { size: 29_000_000 },
              "inkling-windows-x86_64.zip": { size: 27_000_000 },
            },
          }),
          { status: 200, headers: { "content-type": "application/json" } },
        );
      }
      return new Response(null, { status: 404 });
    }) as typeof fetch;

    const channels = await resolveReleaseChannels(mockFetch, { isProduction: false });
    expect(requested).toEqual([LATEST_MANIFEST_URL, NIGHTLY_MANIFEST_URL, GITHUB_RELEASES_API]);
    expect(channels.defaultChannel).toBe("beta");
    expect(channels.stable).toBeNull();
    expect(channels.beta?.mac).toBe(
      "https://dl.getinkling.dev/nightly/inkling-macos-aarch64.tar.gz",
    );
    expect(channels.beta?.deb).toBeNull();

    const latest = await resolveLatestRelease(mockFetch, { isProduction: false });
    expect(latest?.channel).toBe("nightly");
  });

  test("falls back to GitHub Releases API splitting stable and beta prereleases cleanly", async () => {
    const requested: string[] = [];
    const mockFetch = (async (input) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      requested.push(url);
      if (url === GITHUB_RELEASES_API) {
        return new Response(
          JSON.stringify([
            {
              tag_name: "v0.2.0-beta.1",
              published_at: "2026-12-28T00:00:00Z",
              draft: false,
              prerelease: true,
              assets: [
                {
                  name: "inkling-0.2.0-beta.1-macos-aarch64.tar.gz",
                  browser_download_url:
                    "https://github.com/getinkling/inkling/releases/download/v0.2.0-beta.1/inkling-0.2.0-beta.1-macos-aarch64.tar.gz",
                  size: 21_000_000,
                },
              ],
            },
            {
              tag_name: "v0.1.1",
              published_at: "2026-12-27T18:00:00Z",
              draft: false,
              prerelease: false,
              assets: [
                {
                  name: "inkling-0.1.1-macos-aarch64.tar.gz",
                  browser_download_url:
                    "https://github.com/getinkling/inkling/releases/download/v0.1.1/inkling-0.1.1-macos-aarch64.tar.gz",
                  size: 20_000_000,
                },
                {
                  name: "inkling-0.1.1-windows-x86_64.zip",
                  browser_download_url:
                    "https://github.com/getinkling/inkling/releases/download/v0.1.1/inkling-0.1.1-windows-x86_64.zip",
                  size: 22_000_000,
                },
              ],
            },
          ]),
          { status: 200, headers: { "content-type": "application/json" } },
        );
      }
      return new Response(null, { status: 404 });
    }) as typeof fetch;

    const channels = await resolveReleaseChannels(mockFetch, { isProduction: false });
    expect(requested).toEqual([LATEST_MANIFEST_URL, NIGHTLY_MANIFEST_URL, GITHUB_RELEASES_API]);
    expect(channels.defaultChannel).toBe("stable");
    expect(channels.stable?.mac).toBe(
      "https://dl.getinkling.dev/v0.1.1/inkling-0.1.1-macos-aarch64.tar.gz",
    );
    expect(channels.beta?.mac).toBe(
      "https://dl.getinkling.dev/v0.2.0-beta.1/inkling-0.2.0-beta.1-macos-aarch64.tar.gz",
    );
  });

  test("returns empty channels and null latest when all release sources return 404", async () => {
    const mockFetch = (async () => new Response(null, { status: 404 })) as typeof fetch;
    const channels = await resolveReleaseChannels(mockFetch, { isProduction: false });
    expect(channels).toEqual({ stable: null, beta: null, defaultChannel: "stable" });
    expect(await resolveLatestRelease(mockFetch, { isProduction: false })).toBeNull();
  });
});
