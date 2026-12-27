import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const SEMVER_RE = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;

export function readRootVersion(root: string): string {
  const version = readFileSync(join(root, "VERSION"), "utf8").trim();
  if (!SEMVER_RE.test(version)) {
    throw new Error(`Invalid VERSION "${version}" — expected semver (e.g. 0.1.1).`);
  }
  return version;
}

/** Chrome MV3 manifest_version 3 requires a 1-4 dot-separated numeric version. */
export function chromeManifestVersion(version: string): string {
  return version.split(/[-+]/)[0]!;
}

export function collectJsonTargets(root: string): string[] {
  const targets: string[] = [
    join(root, "package.json"),
    join(root, "crates/inkling-desktop/tauri.conf.json"),
    join(root, "apps/extension/manifest.chrome.json"),
  ];
  for (const dir of ["packages", "apps"]) {
    const base = join(root, dir);
    if (!existsSync(base)) continue;
    for (const entry of readdirSync(base, { withFileTypes: true })) {
      if (!entry.isDirectory()) continue;
      const pkg = join(base, entry.name, "package.json");
      if (existsSync(pkg)) targets.push(pkg);
    }
  }
  return targets.filter((p) => existsSync(p)).sort();
}

export function checkOrSyncVersions(root: string, sync: boolean): string[] {
  const expected = readRootVersion(root);
  const chromeExpected = chromeManifestVersion(expected);
  const mismatches: string[] = [];

  // 1. Cargo.toml [workspace.package] version
  const cargoPath = join(root, "Cargo.toml");
  if (existsSync(cargoPath)) {
    const raw = readFileSync(cargoPath, "utf8");
    const match = raw.match(/(\[workspace\.package\][\s\S]*?^version\s*=\s*")([^"]+)(")/m);
    if (!match) {
      mismatches.push("Cargo.toml: missing [workspace.package] version");
    } else if (match[2] !== expected) {
      if (sync) {
        const updated = raw.replace(
          /(\[workspace\.package\][\s\S]*?^version\s*=\s*")([^"]+)(")/m,
          `$1${expected}$3`,
        );
        writeFileSync(cargoPath, updated);
      } else {
        mismatches.push(`Cargo.toml: found ${match[2]}, expected ${expected}`);
      }
    }
  }

  // 2. JSON manifests (package.json, tauri.conf.json, manifest.chrome.json)
  for (const file of collectJsonTargets(root)) {
    const raw = readFileSync(file, "utf8");
    const data = JSON.parse(raw) as { version?: string };
    const want = file.endsWith("manifest.chrome.json") ? chromeExpected : expected;
    if (data.version !== want) {
      if (sync) {
        data.version = want;
        writeFileSync(file, `${JSON.stringify(data, null, 2)}\n`);
      } else {
        mismatches.push(`${file}: found ${String(data.version)}, expected ${want}`);
      }
    }
  }

  return mismatches;
}

if (import.meta.main) {
  const mode = process.argv[2] ?? "--check";
  const root = resolve(import.meta.dir, "../..");
  if (mode === "--sync") {
    checkOrSyncVersions(root, true);
    console.log(`Synced all manifests to VERSION ${readRootVersion(root)}`);
  } else if (mode === "--check") {
    const mismatches = checkOrSyncVersions(root, false);
    if (mismatches.length > 0) {
      console.error("Version drift detected against root VERSION file:");
      for (const line of mismatches) console.error(`  - ${line}`);
      console.error("Run `make version-sync` to align all manifests.");
      process.exit(1);
    }
    console.log(`All manifests match VERSION ${readRootVersion(root)}`);
  } else {
    console.error("Usage: bun tools/repo/version.ts [--check|--sync]");
    process.exit(64);
  }
}
