import { execFileSync } from "node:child_process";
import { describe, expect, test } from "bun:test";
import { findTrackedFileViolations, scansUserPaths } from "./tracked-files.ts";

const reading = (contents: Record<string, string>) => (path: string) => contents[path] ?? "";

describe("findTrackedFileViolations", () => {
  test.each([
    "library/inkling.db",
    "library/inkling.sqlite",
    "library/inkling.sqlite3",
    "library/inkling.db-wal",
    "library/inkling.db-shm",
    "models/embedder.onnx",
    "models/embedder.safetensors",
    "models/embedder.gguf",
  ])("flags tracked database, model, or embedding file %s", (file) => {
    expect(findTrackedFileViolations([file], () => "")).toEqual([
      { file, rule: "binary-artifact" },
    ]);
  });

  test("tracks only results-latest.json and summary.md under benchmarks/results", () => {
    const files = [
      "benchmarks/results/results-latest.json",
      "benchmarks/results/summary.md",
      "benchmarks/results/run-2026-12-06.json",
      "benchmarks/results/archive/summary.md",
    ];
    expect(findTrackedFileViolations(files, () => "")).toEqual([
      { file: "benchmarks/results/run-2026-12-06.json", rule: "benchmark-result" },
      { file: "benchmarks/results/archive/summary.md", rule: "benchmark-result" },
    ]);
  });

  test.each([
    ["C:\\Users\\me\\library", "C:\\Users\\me"],
    ["C:/Users/me/library", "C:/Users/me"],
    ["/Users/me/library", "/Users/me"],
    ["/home/me/library", "/home/me"],
  ])("flags absolute user path %s", (path, match) => {
    const file = "apps/desktop/src/config.ts";
    expect(
      findTrackedFileViolations([file], reading({ [file]: `const root = "${path}";` })),
    ).toEqual([{ file, rule: "user-path", line: 1, match }]);
  });

  test.each(["localhost:5173", "127.0.0.1:8317"])("flags localhost port %s", (match) => {
    const file = "apps/desktop/src/config.ts";
    expect(
      findTrackedFileViolations([file], reading({ [file]: `fetch("http://${match}/v1");` })),
    ).toEqual([{ file, rule: "localhost-port", line: 1, match }]);
  });

  test("exempts test fixtures and the changelog from the user path scan", () => {
    const files = ["apps/desktop/src/config.test.ts", "docs/changelog.md"];
    const read = reading(Object.fromEntries(files.map((file) => [file, "C:/Users/me"])));
    expect(findTrackedFileViolations(files, read)).toEqual([]);
  });

  // Windows antivirus can serialize the hundreds of file opens past the 5s default.
  test("passes the real tree", async () => {
    const files = execFileSync("git", ["ls-files"], { encoding: "utf8" })
      .trim()
      .split("\n")
      .filter(Boolean);
    const texts = new Map(
      await Promise.all(
        files
          .filter(scansUserPaths)
          .map(async (file) => [file, await Bun.file(file).text()] as const),
      ),
    );
    expect(findTrackedFileViolations(files, (path) => texts.get(path) ?? "")).toEqual([]);
  }, 15_000);
});
