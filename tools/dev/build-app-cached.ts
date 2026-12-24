// dev:app's build cache. `build:app` itself always rebuilds for packaging and CI; only the
// desktop dev launcher reuses output whose source fingerprint is unchanged.

import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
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
  "dist/desktop/main.mjs",
  "dist/desktop/service.mjs",
  "dist/desktop/worker.mjs",
  "dist/desktop/library-worker.mjs",
  "dist/desktop/migrate.mjs",
  "dist/desktop/cli.mjs",
  "dist/desktop/preload.cjs",
  "dist/desktop/screenshot-preload.cjs",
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

function gitOutput(args: string[]) {
  return execFileSync("git", args, {
    cwd: workspace,
    encoding: "utf8",
    maxBuffer: 1 << 26,
  });
}

function nulSeparated(output: string) {
  return output.split("\0").filter(Boolean);
}

function sourceFiles() {
  const tracked = gitOutput(["ls-files", "-sz", "--", ...inputs]);
  const changed = nulSeparated(gitOutput(["diff", "--name-only", "-z", "HEAD", "--", ...inputs]));
  const untracked = nulSeparated(
    gitOutput(["ls-files", "-oz", "--exclude-standard", "--", ...inputs]),
  );
  const dirty = [
    ...changed,
    ...untracked,
    ...dotenvInputs.filter((file) => existsSync(join(workspace, file))),
  ];
  return { dirty, tracked };
}

export function fingerprintSources({
  fileHash,
  bunVersion,
  head,
  environment,
}: {
  fileHash: string;
  bunVersion: string;
  head: string;
  environment: Record<string, string | undefined>;
}) {
  const hash = createHash("sha256");
  hash.update(fileHash);
  hash.update("\0bun\0");
  hash.update(bunVersion);
  hash.update("\0head\0");
  hash.update(head);
  for (const [name, value] of Object.entries(environment).sort()) {
    if (!name.startsWith("VITE_")) continue;
    hash.update("\0");
    hash.update(name);
    hash.update("=");
    hash.update(value ?? "");
  }
  return hash.digest("hex");
}

function sourceHash() {
  const head = gitOutput(["rev-parse", "HEAD"]).trim();
  const sources = sourceFiles();
  const fileHash = createHash("sha256");
  fileHash.update(sources.tracked);
  fileHash.update("\0dirty\0");
  fileHash.update(hashFiles(workspace, sources.dirty));
  return fingerprintSources({
    fileHash: fileHash.digest("hex"),
    bunVersion: Bun.version,
    head,
    environment: process.env,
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
  const current = sourceHash();
  if (validCachedBuild(workspace, stamp, current)) {
    console.log("dev:app build inputs are unchanged; skipping build:app");
    return;
  }
  const { status } = spawnSync("bun", ["run", "build:app"], { cwd: workspace, stdio: "inherit" });
  if (status !== 0) process.exit(status ?? 1);
  const missing = missingOutputs(workspace);
  if (missing.length > 0) {
    console.error(`build:app finished without ${missing.join(", ")}`);
    process.exit(1);
  }
  writeStamp(current);
}

if (import.meta.main) main();

export const buildAppCache = { inputs, missingOutputs, requiredOutputs, stamp };
