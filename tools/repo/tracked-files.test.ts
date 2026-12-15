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

  test("exempts test fixtures from the user path scan", () => {
    const files = ["apps/desktop/src/config.test.ts"];
    const read = reading(Object.fromEntries(files.map((file) => [file, "C:/Users/me"])));
    expect(findTrackedFileViolations(files, read)).toEqual([]);
  });

  test.each(["#[cfg(test)]", '#[cfg(all(test, target_os = "linux"))]'])(
    "ignores loopback fixtures inside Rust test-gated modules (%s)",
    (attribute) => {
      const file = "apps/companion/src/capture.rs";
      const source = [
        'const PRODUCTION: &str = "http://localhost:4310";',
        "",
        attribute,
        "mod tests {",
        "    #[test]",
        "    fn nested_braces_do_not_end_the_module() {",
        '        let fixture = r#"{',
        '            "url": "http://127.0.0.1:3000"',
        '        }"#;',
        "        // } does not close the module",
        "        let brace = '}';",
        "        if fixture.contains('{') {",
        '            assert_eq!("localhost:47872", "localhost:47872");',
        "        }",
        "    }",
        "}",
        'const AFTER_TESTS: &str = "http://127.0.0.1:47872";',
      ].join("\n");
      expect(findTrackedFileViolations([file], reading({ [file]: source }))).toEqual([
        { file, rule: "localhost-port", line: 1, match: "localhost:4310" },
        { file, rule: "localhost-port", line: 17, match: "127.0.0.1:47872" },
      ]);
    },
  );

  test("still flags production Rust loopback outside test modules", () => {
    const file = "apps/companion/src/gate.rs";
    const source = [
      'const ROOT: &str = "http://127.0.0.1:3000";',
      "#[cfg(not(test))]",
      "mod production {",
      '    pub const URL: &str = "http://localhost:1420";',
      "}",
      '#[cfg(feature = "test-support")]',
      "mod test_support {",
      '    const URL: &str = "http://127.0.0.1:47872";',
      "}",
    ].join("\n");
    expect(findTrackedFileViolations([file], reading({ [file]: source }))).toEqual([
      { file, rule: "localhost-port", line: 1, match: "127.0.0.1:3000" },
      { file, rule: "localhost-port", line: 4, match: "localhost:1420" },
      { file, rule: "localhost-port", line: 8, match: "127.0.0.1:47872" },
    ]);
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
