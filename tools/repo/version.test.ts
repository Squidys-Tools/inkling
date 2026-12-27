import { describe, expect, test } from "bun:test";
import { resolve } from "node:path";
import { checkOrSyncVersions, chromeManifestVersion, readRootVersion } from "./version.ts";

describe("unified VERSION file", () => {
  test("strips prerelease metadata for Chrome manifest version", () => {
    expect(chromeManifestVersion("0.1.1-nightly.20261227")).toBe("0.1.1");
    expect(chromeManifestVersion("1.2.3")).toBe("1.2.3");
  });

  test("all repository manifests match root VERSION", () => {
    const root = resolve(import.meta.dir, "../..");
    const version = readRootVersion(root);
    expect(version.length).toBeGreaterThan(0);
    expect(checkOrSyncVersions(root, false)).toEqual([]);
  });
});
