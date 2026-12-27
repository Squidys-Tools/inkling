import { afterEach, describe, expect, test } from "bun:test";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  buildAppCache,
  fingerprintSources,
  hasGitMetadata,
  hashFiles,
  installFingerprint,
  missingOutputs,
  outputFiles,
  sourceHash,
  validCachedBuild,
} from "./build-app-cached.ts";

const roots: string[] = [];
function root() {
  const directory = mkdtempSync(join(tmpdir(), "inkling-build-cache-"));
  roots.push(directory);
  return directory;
}

afterEach(() => {
  for (const directory of roots.splice(0)) rmSync(directory, { recursive: true, force: true });
});

test("it waits for no bundle that build:app does not make", () => {
  const build = readFileSync(join(import.meta.dir, "../../apps/desktop/build.ts"), "utf8");
  const bundles = buildAppCache.requiredOutputs
    .filter((file) => file.startsWith("dist/desktop/"))
    .map((file) => file.slice("dist/desktop/".length).replace(/\.\w+$/u, ""));
  expect(bundles).toContain("main");
  expect(
    bundles.filter((name) => !new RegExp(`(?<![\\w-])${name}(?![\\w-])`, "u").test(build)),
  ).toEqual([]);
});

describe("hashFiles", () => {
  test("changes when a file changes or is deleted", () => {
    const directory = root();
    writeFileSync(join(directory, "input.ts"), "export const value = 1;\n");
    const first = hashFiles(directory, ["input.ts"]);
    writeFileSync(join(directory, "input.ts"), "export const value = 2;\n");
    const changed = hashFiles(directory, ["input.ts"]);
    rmSync(join(directory, "input.ts"));
    const deleted = hashFiles(directory, ["input.ts"]);
    expect(changed).not.toBe(first);
    expect(deleted).not.toBe(changed);
    expect(deleted).not.toBe(first);
  });

  test("is stable across path separator spellings", () => {
    const directory = root();
    mkdirSync(join(directory, "src"));
    writeFileSync(join(directory, "src", "input.ts"), "export {};\n");
    expect(hashFiles(directory, ["src/input.ts"])).toBe(hashFiles(directory, ["src\\input.ts"]));
  });
});

describe("fingerprintSources", () => {
  const input = {
    fileHash: "files",
    bunVersion: "1.5.0",
    installState: "install",
    environment: {},
  };

  test("changes when the commit embedded in the desktop bundle changes", () => {
    expect(fingerprintSources({ ...input, head: "first" })).not.toBe(
      fingerprintSources({ ...input, head: "second" }),
    );
  });

  test("changes with NODE_ENV, Vite environment and dependency installation state", () => {
    const clean = fingerprintSources({ ...input, head: "head" });
    expect(
      fingerprintSources({ ...input, head: "head", environment: { NODE_ENV: "development" } }),
    ).not.toBe(clean);
    expect(
      fingerprintSources({ ...input, head: "head", environment: { VITE_EXAMPLE: "changed" } }),
    ).not.toBe(clean);
    expect(fingerprintSources({ ...input, head: "head", installState: "changed" })).not.toBe(clean);
  });
});

describe("installFingerprint", () => {
  test("changes when the isolated install entries or a real package version change", () => {
    const directory = root();
    const isolated = join(directory, "node_modules", ".bun", "react@1");
    const installed = join(directory, "node_modules", "local-package");
    mkdirSync(isolated, { recursive: true });
    mkdirSync(installed, { recursive: true });
    writeFileSync(join(installed, "package.json"), '{"name":"local-package","version":"1"}');
    const first = installFingerprint(directory);
    mkdirSync(join(directory, "node_modules", ".bun", "react@2"));
    expect(installFingerprint(directory)).not.toBe(first);
    const second = installFingerprint(directory);
    writeFileSync(join(installed, "package.json"), '{"name":"local-package","version":"2"}');
    expect(installFingerprint(directory)).not.toBe(second);
  });
});

describe("sourceHash", () => {
  function git(directory: string, args: string[]) {
    execFileSync("git", ["-c", "core.autocrlf=false", ...args], {
      cwd: directory,
      stdio: "ignore",
    });
  }

  function commitAll(directory: string, message: string) {
    git(directory, ["add", "-A"]);
    git(directory, [
      "-c",
      "user.name=inkling test",
      "-c",
      "user.email=inkling-test@example.invalid",
      "commit",
      "-m",
      message,
    ]);
  }

  function repository() {
    const directory = root();
    git(directory, ["init", "-b", "main"]);
    git(directory, ["config", "core.autocrlf", "false"]);
    mkdirSync(join(directory, "apps", "renderer"), { recursive: true });
    writeFileSync(join(directory, "apps", "renderer", "input.ts"), "export const value = 1;\n");
    commitAll(directory, "initial");
    return directory;
  }

  test("is stable for a clean tree and changes for unstaged, staged and deleted inputs", () => {
    const directory = repository();
    const input = join(directory, "apps", "renderer", "input.ts");
    const clean = sourceHash(directory, {});
    expect(sourceHash(directory, {})).toBe(clean);

    writeFileSync(input, "export const value = 2;\n");
    const unstaged = sourceHash(directory, {});
    expect(unstaged).not.toBe(clean);

    git(directory, ["add", "apps/renderer/input.ts"]);
    const staged = sourceHash(directory, {});
    expect(staged).not.toBe(clean);
    expect(staged).toBe(unstaged);

    rmSync(input);
    expect(sourceHash(directory, {})).not.toBe(staged);
  });

  test("changes for an untracked input and for a commit", () => {
    const directory = repository();
    const clean = sourceHash(directory, {});
    writeFileSync(join(directory, "apps", "renderer", "new.ts"), "export {};\n");
    expect(sourceHash(directory, {})).not.toBe(clean);

    commitAll(directory, "add input");
    expect(sourceHash(directory, {})).not.toBe(clean);
  });

  test("a source archive has no git metadata, even inside another repository", () => {
    expect(hasGitMetadata(root())).toBe(false);
    const outer = repository();
    const archive = join(outer, "archive");
    mkdirSync(archive);
    expect(hasGitMetadata(outer)).toBe(true);
    expect(hasGitMetadata(archive)).toBe(false);
  });
});

describe("validCachedBuild", () => {
  test("accepts only a matching stamp with every output intact", () => {
    const directory = root();
    mkdirSync(join(directory, "dist", "renderer"), { recursive: true });
    const output = join(directory, "dist", "renderer", "main.js");
    writeFileSync(output, "built");
    const stamp = join(directory, "stamp");
    writeFileSync(stamp, `current\n${hashFiles(directory, outputFiles(directory))}\n`);
    expect(validCachedBuild(directory, stamp, "current", ["dist/renderer/main.js"])).toBe(true);
    expect(validCachedBuild(directory, stamp, "older", ["dist/renderer/main.js"])).toBe(false);
    writeFileSync(output, "corrupted");
    expect(validCachedBuild(directory, stamp, "current", ["dist/renderer/main.js"])).toBe(false);
    rmSync(output);
    expect(validCachedBuild(directory, stamp, "current", ["dist/renderer/main.js"])).toBe(false);
    expect(missingOutputs(directory, ["dist/renderer/main.js"])).toEqual(["dist/renderer/main.js"]);
  });
});
