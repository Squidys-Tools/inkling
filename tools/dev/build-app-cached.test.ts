import { afterEach, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  fingerprintSources,
  hashFiles,
  missingOutputs,
  outputFiles,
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
  test("changes when the commit embedded in the desktop bundle changes", () => {
    const input = { fileHash: "files", bunVersion: "1.5.0", environment: {} };
    expect(fingerprintSources({ ...input, head: "first" })).not.toBe(
      fingerprintSources({ ...input, head: "second" }),
    );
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
