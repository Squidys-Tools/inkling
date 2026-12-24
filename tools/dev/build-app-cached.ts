// dev:app's build cache. `build:app` itself always rebuilds for packaging and CI; only the
// desktop dev launcher reuses output whose source fingerprint is unchanged.

import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  lstatSync,
  readdirSync,
  readFileSync,
  readlinkSync,
  renameSync,
  writeFileSync,
} from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const workspace = fileURLToPath(new URL("../..", import.meta.url));
const inputs = [
  "apps/desktop",
  "apps/renderer",
  "packages",
  "patches",
  ".bun-version",
  ".github/triage/PLAYBOOK.md",
  "bun.lock",
  "bunfig.toml",
  "lunicons.json",
  "package.json",
  "tools/dev/build-app-cached.ts",
  "tools/repo/assert-no-demo-seed.ts",
  "tsconfig.base.json",
];
const dotenvInputs = [
  "apps/renderer/.env",
  "apps/renderer/.env.local",
  "apps/renderer/.env.production",
  "apps/renderer/.env.production.local",
];
const stamp = join(workspace, "dist/.dev-app-build-hash");
const requiredOutputs = [
  "dist/renderer/index.html",
  "dist/renderer/peer.html",
  "dist/renderer/screenshot.html",
  "dist/renderer/assets/stylex.css",
  "dist/renderer/third-party-licenses.json",
  "dist/desktop/main.mjs",
  "dist/desktop/service.mjs",
  "dist/desktop/worker.mjs",
  "dist/desktop/library-worker.mjs",
  "dist/desktop/migrate.mjs",
  "dist/desktop/cli.mjs",
  "dist/desktop/preload.cjs",
  "dist/desktop/screenshot-preload.cjs",
  "dist/desktop/sqlite-snapshot-worker.mjs",
  "dist/desktop/text-inference-thread.mjs",
  "dist/desktop/extract-url-thread.mjs",
  "dist/desktop/updates.mjs",
  "dist/desktop/video-poster.mjs",
  "dist/desktop/triage-playbook.md",
];

export function hashFiles(root: string, files: string[]) {
  const hash = createHash("sha256");
  for (const file of [...new Set(files)].sort()) {
    const normalized = file.replaceAll("\\", "/");
    hash.update(normalized);
    hash.update("\0");
    const path = join(root, normalized);
    if (!existsSync(path)) {
      hash.update("missing\0");
      continue;
    }
    const bytes = readFileSync(path);
    hash.update(String(bytes.byteLength));
    hash.update("\0");
    hash.update(bytes);
  }
  return hash.digest("hex");
}

export function missingOutputs(root: string, outputs = requiredOutputs) {
  return outputs.filter((file) => !existsSync(join(root, file)));
}

export function outputFiles(root: string) {
  const files: string[] = [];
  const walk = (directory: string) => {
    for (const entry of readdirSync(directory, { withFileTypes: true })) {
      const path = join(directory, entry.name);
      if (entry.isDirectory()) walk(path);
      else if (entry.isFile()) files.push(relative(root, path).replaceAll("\\", "/"));
    }
  };
  for (const directory of ["dist/renderer", "dist/desktop"]) {
    const path = join(root, directory);
    if (existsSync(path)) walk(path);
  }
  return files.sort();
}

function gitOutput(root: string, args: string[]) {
  return execFileSync("git", args, {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 1 << 26,
  });
}

export function hasGitMetadata(root: string) {
  try {
    // `--show-prefix` is empty only at the repository root. Unlike comparing it with
    // `--show-toplevel`, this cannot be fooled by Windows short names, junctions or symlinks.
    return (
      execFileSync("git", ["rev-parse", "--show-prefix"], {
        cwd: root,
        encoding: "utf8",
        stdio: "pipe",
      }).trim() === ""
    );
  } catch {
    return false;
  }
}

function nulSeparated(output: string) {
  return output.split("\0").filter(Boolean);
}

function installedPackageState(path: string) {
  const stat = lstatSync(path);
  if (stat.isSymbolicLink()) return `link:${readlinkSync(path).replaceAll("\\", "/")}`;
  if (!stat.isDirectory()) return "other";
  const packageJson = join(path, "package.json");
  if (!existsSync(packageJson)) return "directory";
  const bytes = readFileSync(packageJson);
  return `directory:${bytes.byteLength}:${createHash("sha256").update(bytes).digest("hex")}`;
}

export function installFingerprint(root: string) {
  const modules = join(root, "node_modules");
  if (!existsSync(modules)) return "missing";
  const lines: string[] = [];
  const isolated = join(modules, ".bun");
  for (const entry of existsSync(isolated) ? readdirSync(isolated).sort() : ["missing"])
    lines.push(`.bun/${entry}`);
  const topLevel = readdirSync(modules, { withFileTypes: true }).sort((a, b) =>
    a.name.localeCompare(b.name),
  );
  for (const entry of topLevel) {
    if (entry.name.startsWith(".")) continue;
    const path = join(modules, entry.name);
    if (entry.name.startsWith("@") && entry.isDirectory() && !entry.isSymbolicLink()) {
      for (const child of readdirSync(path).sort())
        lines.push(`${entry.name}/${child}\0${installedPackageState(join(path, child))}`);
    } else {
      lines.push(`${entry.name}\0${installedPackageState(path)}`);
    }
  }
  return lines.join("\n");
}

function sourceFiles(root: string) {
  const changed = nulSeparated(
    gitOutput(root, ["diff", "--name-only", "-z", "HEAD", "--", ...inputs]),
  );
  const untracked = nulSeparated(
    gitOutput(root, ["ls-files", "-oz", "--exclude-standard", "--", ...inputs]),
  );
  return [...changed, ...untracked, ...dotenvInputs.filter((file) => existsSync(join(root, file)))];
}

export function fingerprintSources({
  fileHash,
  bunVersion,
  head,
  installState,
  environment,
}: {
  fileHash: string;
  bunVersion: string;
  head: string;
  installState: string;
  environment: Record<string, string | undefined>;
}) {
  const hash = createHash("sha256");
  hash.update(fileHash);
  hash.update("\0bun\0");
  hash.update(bunVersion);
  hash.update("\0head\0");
  hash.update(head);
  hash.update("\0install\0");
  hash.update(installState);
  for (const [name, value] of Object.entries(environment).sort()) {
    if (name !== "NODE_ENV" && !name.startsWith("VITE_")) continue;
    hash.update("\0");
    hash.update(name);
    hash.update("=");
    hash.update(value ?? "");
  }
  return hash.digest("hex");
}

export function sourceHash(
  root: string,
  environment: Record<string, string | undefined> = process.env,
) {
  const head = gitOutput(root, ["rev-parse", "HEAD"]).trim();
  const fileHash = hashFiles(root, sourceFiles(root));
  return fingerprintSources({
    fileHash,
    bunVersion: Bun.version,
    head,
    installState: installFingerprint(root),
    environment,
  });
}

export function validCachedBuild(
  root: string,
  stampPath: string,
  current: string,
  outputs = requiredOutputs,
) {
  if (!existsSync(stampPath)) return false;
  const [inputHash, outputHash] = readFileSync(stampPath, "utf8").trimEnd().split("\n");
  if (inputHash !== current || outputHash === undefined) return false;
  if (missingOutputs(root, outputs).length > 0) return false;
  return outputHash === hashFiles(root, outputFiles(root));
}

function writeStamp(current: string) {
  const temporary = `${stamp}.tmp`;
  writeFileSync(temporary, `${current}\n${hashFiles(workspace, outputFiles(workspace))}\n`);
  renameSync(temporary, stamp);
}

function main() {
  const git = hasGitMetadata(workspace);
  const current = git ? sourceHash(workspace) : "";
  if (git && validCachedBuild(workspace, stamp, current)) {
    console.log("dev:app build inputs are unchanged; skipping build:app");
    return;
  }
  if (!git) console.log("dev:app source has no git metadata; running build:app without a cache");
  const { status } = spawnSync("bun", ["run", "build:app"], { cwd: workspace, stdio: "inherit" });
  if (status !== 0) process.exit(status ?? 1);
  const missing = missingOutputs(workspace);
  if (missing.length > 0) {
    console.error(`build:app finished without ${missing.join(", ")}`);
    process.exit(1);
  }
  if (git) writeStamp(current);
}

if (import.meta.main) main();

export const buildAppCache = { inputs, missingOutputs, requiredOutputs, stamp };
