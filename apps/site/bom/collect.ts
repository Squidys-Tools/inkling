import { existsSync, readdirSync, readFileSync, realpathSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { countByEcosystem, summarizeLicenses } from "./filter.ts";
import type { BomComponent, BomDocument, BomEcosystem, CollectBomOptions } from "./types.ts";

interface PackageManifest {
  name?: string;
  version?: string;
  license?: string | { type?: string };
  licenses?: Array<{ type?: string } | string>;
  repository?: string | { url?: string };
  homepage?: string;
  dependencies?: Record<string, string>;
  optionalDependencies?: Record<string, string>;
  peerDependencies?: Record<string, string>;
}

interface CargoLockPackage {
  name: string;
  version: string;
  source?: string;
}

const LICENSE_FILE_RE = /^(?:licen[cs]e|copying|notice)(?:\.(?:md|markdown|txt))?$/iu;
const GIT_SCP_RE = /^git@([^:]+):(.+?)(?:\.git)?$/u;
const GITHUB_SHORTHAND_RE = /^(?:github:)?([a-z0-9_.-]+\/[a-z0-9_.-]+)$/iu;
const CARGO_KV_RE = /^([a-z0-9_-]+)\s*=\s*"([^"]*)"/u;
const CARGO_MANIFEST_LICENSE_RE = /^\s*license\s*=\s*"([^"]+)"/mu;
const CARGO_MANIFEST_REPO_RE = /^\s*(?:repository|homepage)\s*=\s*"([^"]+)"/mu;

const ECOSYSTEM_ORDER: Record<BomEcosystem, number> = {
  rust: 0,
  javascript: 1,
  asset: 2,
};

/** Compact inline attributions for non-package visual/font assets bundled with Inkling. */
export const INLINE_ASSET_CREDITS: readonly Omit<BomComponent, "id" | "ecosystem">[] = [
  {
    name: "bloub",
    version: null,
    license: "MIT",
    sourceUrl: "https://github.com/jeremy-prt/bloub",
    description: "Mascot eye model, facial expressions, and blink timing.",
    noticeText: "MIT License — Copyright (c) Jeremy Prt (github.com/jeremy-prt/bloub).",
  },
  {
    name: "border-beam",
    version: null,
    license: "MIT",
    sourceUrl: "https://github.com/Jakubantalik/Libraries.dev/tree/main/packages/border-beam",
    description: "Card loading shimmer gradient palette.",
    noticeText: "MIT License — Copyright (c) Jakub Antalik (border-beam).",
  },
  {
    name: "React Bits Gradual Blur",
    version: null,
    license: "MIT + Commons Clause",
    sourceUrl: "https://reactbits.dev/animations/gradual-blur",
    description: "Top and bottom scroll edge blur effect in the library view.",
    noticeText: "MIT License + Commons Clause — React Bits Gradual Blur component.",
  },
  {
    name: "Rare UI Grid Reveal",
    version: null,
    license: "MIT + Commons Clause + Attribution",
    sourceUrl: "https://rareui.com/components/gridreveal",
    description: "Welcome screen split-grid photo reveal animation.",
    noticeText: "MIT + Commons Clause + Attribution — Rare UI Grid Reveal component.",
  },
  {
    name: "Lobe Icons",
    version: null,
    license: "MIT",
    sourceUrl: "https://github.com/lobehub/lobe-icons",
    description: "AI tool brand icons shown in Settings -> AI tools.",
    noticeText: "MIT License — Copyright (c) LobeHub. Brand trademarks belong to their owners.",
  },
  {
    name: "Devicon",
    version: null,
    license: "MIT",
    sourceUrl: "https://github.com/devicons/devicon",
    description: "Editor icon artwork shown in Settings -> AI tools.",
    noticeText:
      "MIT License — Copyright (c) Devicon contributors. Trademarks belong to their owners.",
  },
  {
    name: "Fontsource & SIL OFL Typefaces",
    version: null,
    license: "OFL-1.1",
    sourceUrl: "https://fontsource.org",
    description:
      "Self-hosted reading and interface fonts (DM Sans, DM Mono, Inter, Newsreader, Lora, Literata, and companion serif/sans families).",
    noticeText:
      "SIL Open Font License 1.1 — Bundled locally via @fontsource packages for offline rendering.",
  },
];

function safeReadFile(filePath: string): string | null {
  try {
    return readFileSync(filePath, "utf8");
  } catch {
    return null;
  }
}

function readJson<T>(filePath: string): T | null {
  const raw = safeReadFile(filePath);
  if (!raw) return null;
  try {
    return JSON.parse(raw) as T;
  } catch {
    return null;
  }
}

function normalizeHttpSourceUrl(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  let candidate = trimmed.replace(/^git\+/u, "").replace(/^git:\/\//u, "https://");
  const scp = GIT_SCP_RE.exec(candidate);
  if (scp) {
    candidate = `https://${scp[1]}/${scp[2]}`;
  } else if (!candidate.includes("://")) {
    const shorthand = GITHUB_SHORTHAND_RE.exec(candidate);
    if (shorthand) {
      candidate = `https://github.com/${shorthand[1]}`;
    } else {
      return null;
    }
  }
  candidate = candidate.replace(/\.git$/u, "");
  try {
    const parsed = new URL(candidate);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    if (parsed.username || parsed.password || !parsed.hostname) return null;
    return parsed.toString().replace(/\/$/u, "");
  } catch {
    return null;
  }
}

/** Extracts a safe external `http(s)` repository or homepage URL from a package manifest. */
export function sourceUrlOf(
  manifest: Pick<PackageManifest, "repository" | "homepage">,
): string | null {
  const repoRaw =
    typeof manifest.repository === "string" ? manifest.repository : manifest.repository?.url;
  const repoUrl = repoRaw ? normalizeHttpSourceUrl(repoRaw) : null;
  if (repoUrl) return repoUrl;
  return manifest.homepage ? normalizeHttpSourceUrl(manifest.homepage) : null;
}

function licenseOf(manifest: PackageManifest): string {
  if (typeof manifest.license === "string" && manifest.license.trim()) {
    return manifest.license.trim();
  }
  if (typeof manifest.license === "object" && manifest.license?.type?.trim()) {
    return manifest.license.type.trim();
  }
  if (Array.isArray(manifest.licenses)) {
    const parts = manifest.licenses
      .map((item) => (typeof item === "string" ? item.trim() : (item?.type?.trim() ?? "")))
      .filter(Boolean);
    if (parts.length > 0) return parts.join(" OR ");
  }
  return "Unknown";
}

function noticeTextInDir(dir: string): string {
  let entries: string[];
  try {
    entries = readdirSync(dir);
  } catch {
    return "";
  }
  const matched = entries
    .filter((entry) => LICENSE_FILE_RE.test(entry))
    .sort((a, b) => a.localeCompare(b, "en"));
  for (const name of matched) {
    const full = join(dir, name);
    try {
      if (!statSync(full).isFile()) continue;
      const text = readFileSync(full, "utf8").trim();
      if (text) return text;
    } catch {
      continue;
    }
  }
  return "";
}

/** Parses external Rust crates from a `Cargo.lock` document, excluding local workspace members. */
export function parseCargoLock(lockContent: string): CargoLockPackage[] {
  const packages: CargoLockPackage[] = [];
  let current: Partial<CargoLockPackage> | null = null;

  const flush = () => {
    if (current?.name && current.version && current.source) {
      packages.push({
        name: current.name,
        version: current.version,
        source: current.source,
      });
    }
  };

  for (const rawLine of lockContent.split(/\r?\n/u)) {
    const line = rawLine.trim();
    if (line === "[[package]]") {
      flush();
      current = {};
      continue;
    }
    if (!current || !line || line.startsWith("#")) continue;
    if (line.startsWith("[")) {
      flush();
      current = null;
      continue;
    }
    const kv = CARGO_KV_RE.exec(line);
    if (!kv) continue;
    const [, key, value] = kv;
    if (key === "name") current.name = value;
    else if (key === "version") current.version = value;
    else if (key === "source") current.source = value;
  }
  flush();
  return packages;
}

function findCargoRegistryDirs(cargoHome?: string): string[] {
  const root = cargoHome ?? process.env.CARGO_HOME ?? join(homedir(), ".cargo");
  const srcRoot = join(root, "registry", "src");
  if (!existsSync(srcRoot)) return [];
  try {
    return readdirSync(srcRoot, { withFileTypes: true })
      .filter((entry) => entry.isDirectory())
      .map((entry) => join(srcRoot, entry.name));
  } catch {
    return [];
  }
}

function readCachedCrateMetadata(
  registryDirs: readonly string[],
  name: string,
  version: string,
): { license: string | null; sourceUrl: string | null; noticeText: string } {
  const folderName = `${name}-${version}`;
  for (const regDir of registryDirs) {
    const crateDir = join(regDir, folderName);
    const manifestPath = join(crateDir, "Cargo.toml");
    const toml = safeReadFile(manifestPath);
    if (!toml) continue;
    const license = CARGO_MANIFEST_LICENSE_RE.exec(toml)?.[1]?.trim() ?? null;
    const rawRepo = CARGO_MANIFEST_REPO_RE.exec(toml)?.[1]?.trim() ?? null;
    const sourceUrl = rawRepo ? normalizeHttpSourceUrl(rawRepo) : null;
    const noticeText = noticeTextInDir(crateDir);
    return { license, sourceUrl, noticeText };
  }
  return { license: null, sourceUrl: null, noticeText: "" };
}

function collectRustComponents(workspaceRoot: string, cargoHome?: string): BomComponent[] {
  const lockRaw = safeReadFile(join(workspaceRoot, "Cargo.lock"));
  if (!lockRaw) return [];

  const registryDirs = findCargoRegistryDirs(cargoHome);
  const crates = parseCargoLock(lockRaw);
  const seen = new Set<string>();
  const out: BomComponent[] = [];

  for (const pkg of crates) {
    const id = `rust:${pkg.name}@${pkg.version}`;
    if (seen.has(id)) continue;
    seen.add(id);

    const cached = readCachedCrateMetadata(registryDirs, pkg.name, pkg.version);
    const defaultUrl = pkg.source?.startsWith("git+")
      ? normalizeHttpSourceUrl(pkg.source.replace(/^git\+/u, "").split(/[?#]/u)[0] ?? "")
      : `https://crates.io/crates/${encodeURIComponent(pkg.name)}/${encodeURIComponent(pkg.version)}`;

    out.push({
      id,
      name: pkg.name,
      version: pkg.version,
      ecosystem: "rust",
      license: cached.license ?? "See crates.io",
      sourceUrl: cached.sourceUrl ?? defaultUrl,
      noticeText: cached.noticeText,
    });
  }

  return out;
}

function findNodePackageDir(name: string, fromDir: string, stopAt: string): string | null {
  let cursor = resolve(fromDir);
  const root = resolve(stopAt);
  while (true) {
    const candidate = join(cursor, "node_modules", name);
    if (existsSync(join(candidate, "package.json"))) {
      try {
        return realpathSync(candidate);
      } catch {
        return candidate;
      }
    }
    if (cursor === root) return null;
    const parent = dirname(cursor);
    if (parent === cursor) return null;
    cursor = parent;
  }
}

function isLocalWorkspacePackage(pkgDir: string, workspaceRoot: string, name?: string): boolean {
  if (name?.startsWith("inkling-")) return true;
  const normalizedRoot = resolve(workspaceRoot);
  const normalizedPkg = resolve(pkgDir);
  const inPackages =
    normalizedPkg.startsWith(join(normalizedRoot, "packages")) ||
    normalizedPkg.startsWith(join(normalizedRoot, "apps"));
  return inPackages && !normalizedPkg.includes(`${join("node_modules", "")}`);
}

/** Resolves unique `node_modules` package root directories from Vite module IDs. */
export function packageDirsOf(moduleIds: Iterable<string>): Set<string> {
  const dirs = new Set<string>();
  for (const rawId of moduleIds) {
    const cleanId = rawId.split(/[?#]/u)[0] ?? "";
    if (!cleanId.includes("node_modules")) continue;
    let cursor = dirname(cleanId);
    while (cursor.includes("node_modules")) {
      if (existsSync(join(cursor, "package.json"))) {
        try {
          dirs.add(realpathSync(cursor));
        } catch {
          dirs.add(cursor);
        }
        break;
      }
      const parent = dirname(cursor);
      if (parent === cursor) break;
      cursor = parent;
    }
  }
  return dirs;
}

function workspaceManifestDirs(workspaceRoot: string): string[] {
  const dirs = [workspaceRoot];
  for (const group of ["apps", "packages"]) {
    const base = join(workspaceRoot, group);
    if (!existsSync(base)) continue;
    try {
      for (const entry of readdirSync(base, { withFileTypes: true })) {
        if (!entry.isDirectory()) continue;
        const candidate = join(base, entry.name);
        if (existsSync(join(candidate, "package.json"))) {
          dirs.push(candidate);
        }
      }
    } catch {
      continue;
    }
  }
  return dirs;
}

function collectJavaScriptComponents(
  workspaceRoot: string,
  bundledPackageDirs: Iterable<string> = [],
): BomComponent[] {
  const visitedDirs = new Set<string>();
  const listedIds = new Set<string>();
  const out: BomComponent[] = [];
  const queue: Array<{ name: string; fromDir: string }> = [];

  for (const manifestDir of workspaceManifestDirs(workspaceRoot)) {
    const manifest = readJson<PackageManifest>(join(manifestDir, "package.json"));
    if (!manifest) continue;
    for (const dep of Object.keys({
      ...manifest.dependencies,
      ...manifest.optionalDependencies,
    })) {
      queue.push({ name: dep, fromDir: manifestDir });
    }
  }

  const recordPackageDir = (dir: string): PackageManifest | null => {
    const manifest = readJson<PackageManifest>(join(dir, "package.json"));
    if (!manifest?.name) return null;
    if (isLocalWorkspacePackage(dir, workspaceRoot, manifest.name)) return manifest;
    const version = manifest.version?.trim() || null;
    const id = `javascript:${manifest.name}@${version ?? ""}`;
    if (listedIds.has(id)) return manifest;
    listedIds.add(id);

    out.push({
      id,
      name: manifest.name,
      version,
      ecosystem: "javascript",
      license: licenseOf(manifest),
      sourceUrl: sourceUrlOf(manifest),
      noticeText: noticeTextInDir(dir),
    });
    return manifest;
  };

  while (queue.length > 0) {
    const next = queue.shift()!;
    const pkgDir = findNodePackageDir(next.name, next.fromDir, workspaceRoot);
    if (!pkgDir || visitedDirs.has(pkgDir)) continue;
    visitedDirs.add(pkgDir);
    const manifest = recordPackageDir(pkgDir);
    if (!manifest) continue;
    for (const dep of Object.keys({
      ...manifest.dependencies,
      ...manifest.optionalDependencies,
    })) {
      queue.push({ name: dep, fromDir: pkgDir });
    }
  }

  for (const bundledDir of bundledPackageDirs) {
    if (visitedDirs.has(bundledDir)) continue;
    visitedDirs.add(bundledDir);
    recordPackageDir(bundledDir);
  }

  return out;
}

function collectAssetComponents(): BomComponent[] {
  return INLINE_ASSET_CREDITS.map((credit) => ({
    ...credit,
    id: `asset:${credit.name.toLowerCase().replace(/\s+/gu, "-")}`,
    ecosystem: "asset",
  }));
}

/**
 * Builds a unified, deterministic Bill of Materials covering Inkling's Rust crates
 * (`Cargo.lock`), JavaScript production dependencies (`node_modules`), and bundled
 * font/icon/UI asset credits. Runs purely offline at build time.
 */
export function collectBom(workspaceRoot: string, options: CollectBomOptions = {}): BomDocument {
  const root = resolve(workspaceRoot);
  const appVersion = safeReadFile(join(root, "VERSION"))?.trim() || "0.0.0";
  const rust = collectRustComponents(root, options.cargoHome);
  const javascript = collectJavaScriptComponents(root, options.bundledPackageDirs);
  const assets = options.includeAssets === false ? [] : collectAssetComponents();

  const components = [...rust, ...javascript, ...assets].sort(
    (a, b) =>
      ECOSYSTEM_ORDER[a.ecosystem] - ECOSYSTEM_ORDER[b.ecosystem] ||
      a.name.localeCompare(b.name, "en", { sensitivity: "base" }) ||
      (a.version ?? "").localeCompare(b.version ?? "", "en"),
  );

  return {
    schemaVersion: 1,
    appVersion,
    ecosystems: countByEcosystem(components),
    licenseSummary: summarizeLicenses(components),
    components,
  };
}
