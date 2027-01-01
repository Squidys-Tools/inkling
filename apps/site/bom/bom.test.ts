import { afterEach, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { collectBom, parseCargoLock, sourceUrlOf } from "./collect.ts";
import { countByEcosystem, filterBomComponents, summarizeLicenses } from "./filter.ts";

const tempDirs: string[] = [];

function makeTempDir(): string {
  const dir = mkdtempSync(join(tmpdir(), "inkling-bom-test-"));
  tempDirs.push(dir);
  return dir;
}

afterEach(() => {
  while (tempDirs.length > 0) {
    rmSync(tempDirs.pop()!, { recursive: true, force: true });
  }
});

describe("inkling-bom", () => {
  test("parses Cargo.lock registry and git crates while excluding local workspace members", () => {
    const lock = `
version = 4

[[package]]
name = "inkling-core"
version = "0.1.1"

[[package]]
name = "serde"
version = "1.0.230"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "custom-git-crate"
version = "0.2.0"
source = "git+https://github.com/example/custom-git-crate.git#abcdef"
`;
    const parsed = parseCargoLock(lock);
    expect(parsed).toEqual([
      {
        name: "serde",
        version: "1.0.230",
        source: "registry+https://github.com/rust-lang/crates.io-index",
      },
      {
        name: "custom-git-crate",
        version: "0.2.0",
        source: "git+https://github.com/example/custom-git-crate.git#abcdef",
      },
    ]);
  });

  test("normalizes repository and homepage URLs safely while rejecting unsafe schemes", () => {
    expect(sourceUrlOf({ repository: "git+https://github.com/a/b.git" })).toBe(
      "https://github.com/a/b",
    );
    expect(sourceUrlOf({ repository: { url: "git://github.com/a/b.git" } })).toBe(
      "https://github.com/a/b",
    );
    expect(sourceUrlOf({ repository: "git@github.com:a/b.git" })).toBe("https://github.com/a/b");
    expect(sourceUrlOf({ repository: "github:a/b" })).toBe("https://github.com/a/b");
    expect(sourceUrlOf({ repository: "a/b" })).toBe("https://github.com/a/b");
    expect(sourceUrlOf({ homepage: "https://example.com/" })).toBe("https://example.com");
    expect(sourceUrlOf({ repository: "file:../local" })).toBeNull();
    expect(sourceUrlOf({ homepage: "javascript:alert(1)" })).toBeNull();
  });

  test("collects unified Rust, JS, and Asset BOM deterministically from a workspace", () => {
    const root = makeTempDir();
    writeFileSync(join(root, "VERSION"), "0.1.1\n");
    writeFileSync(
      join(root, "Cargo.lock"),
      `
version = 4

[[package]]
name = "inkling-server"
version = "0.1.1"

[[package]]
name = "tokio"
version = "1.55.1"
source = "registry+https://github.com/rust-lang/crates.io-index"
`,
    );
    writeFileSync(
      join(root, "package.json"),
      JSON.stringify({
        name: "test-workspace",
        dependencies: { react: "19.0.0" },
      }),
    );

    const reactDir = join(root, "node_modules", "react");
    mkdirSync(reactDir, { recursive: true });
    writeFileSync(
      join(reactDir, "package.json"),
      JSON.stringify({
        name: "react",
        version: "19.0.0",
        license: "MIT",
        repository: "https://github.com/facebook/react.git",
        dependencies: { scheduler: "0.25.0" },
      }),
    );
    writeFileSync(join(reactDir, "LICENSE"), "MIT License\nCopyright Meta");

    const schedDir = join(root, "node_modules", "scheduler");
    mkdirSync(schedDir, { recursive: true });
    writeFileSync(
      join(schedDir, "package.json"),
      JSON.stringify({
        name: "scheduler",
        version: "0.25.0",
        license: "MIT",
      }),
    );

    const cargoCache = join(
      root,
      ".cargo-test",
      "registry",
      "src",
      "index.crates.io-test",
      "tokio-1.55.1",
    );
    mkdirSync(cargoCache, { recursive: true });
    writeFileSync(
      join(cargoCache, "Cargo.toml"),
      `[package]\nname = "tokio"\nversion = "1.55.1"\nlicense = "MIT"\nrepository = "https://github.com/tokio-rs/tokio"\n`,
    );
    writeFileSync(join(cargoCache, "LICENSE"), "MIT License\nCopyright Tokio Contributors");

    const doc = collectBom(root, { cargoHome: join(root, ".cargo-test") });
    expect(doc.schemaVersion).toBe(1);
    expect(doc.appVersion).toBe("0.1.1");
    expect(doc.ecosystems.rust).toBe(1);
    expect(doc.ecosystems.javascript).toBe(2);
    expect(doc.ecosystems.asset).toBeGreaterThan(0);

    const tokio = doc.components.find((c) => c.name === "tokio");
    expect(tokio).toMatchObject({
      ecosystem: "rust",
      version: "1.55.1",
      license: "MIT",
      sourceUrl: "https://github.com/tokio-rs/tokio",
    });
    expect(tokio?.noticeText).toContain("Tokio Contributors");

    const react = doc.components.find((c) => c.name === "react");
    expect(react).toMatchObject({
      ecosystem: "javascript",
      version: "19.0.0",
      license: "MIT",
      sourceUrl: "https://github.com/facebook/react",
    });

    expect(countByEcosystem(doc.components)).toEqual(doc.ecosystems);
    expect(summarizeLicenses(doc.components, "rust")).toEqual([{ license: "MIT", count: 1 }]);
    expect(
      filterBomComponents(doc.components, { ecosystem: "javascript", query: "react" }).map(
        (c) => c.name,
      ),
    ).toEqual(["react"]);
    expect(
      filterBomComponents(doc.components, {
        ecosystem: "all",
        licenses: new Set(["OFL-1.1"]),
      }).every((c) => c.license === "OFL-1.1"),
    ).toBe(true);
  });
});
