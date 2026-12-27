import { expect, test } from "bun:test";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import {
  compilerBinary,
  incrementalTypecheckArguments,
  TYPECHECK_BUILD_INFO_DIRECTORY,
  TYPECHECK_PROJECTS,
  typecheckProjects,
} from "./typecheck-incremental.ts";

const repository = resolve(import.meta.dir, "..", "..");
const binary = compilerBinary(repository);

function write(path: string, text: string) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
}

function tsconfig(compilerOptions: Record<string, unknown> = {}) {
  return `${JSON.stringify(
    {
      compilerOptions: {
        target: "ES2023",
        module: "ESNext",
        moduleResolution: "bundler",
        allowImportingTsExtensions: true,
        noEmit: true,
        strict: true,
        ...compilerOptions,
      },
      include: ["src"],
    },
    null,
    2,
  )}\n`;
}

function fixture() {
  const root = mkdtempSync(join(tmpdir(), "inkling-incremental-typecheck-"));
  write(join(root, "base", "tsconfig.json"), tsconfig());
  write(join(root, "base", "src", "util.ts"), "export const value = 1;\n");
  write(join(root, "app", "tsconfig.json"), tsconfig());
  write(
    join(root, "app", "src", "use.ts"),
    'import { value } from "../../base/src/util.ts";\nconst numeric: number = value;\nexport { numeric };\n',
  );
  return root;
}

function run(root: string, projects: readonly string[] = ["base", "app"]) {
  return typecheckProjects({
    workspace: root,
    projects,
    buildInfoDirectory: join(root, "state"),
    binary,
  });
}

test("the changed-file check keeps the full project list and stores compiler state in ignored artifacts", () => {
  const argumentsForRenderer = incrementalTypecheckArguments(
    "apps/renderer",
    join("workspace", TYPECHECK_BUILD_INFO_DIRECTORY),
  );
  expect(TYPECHECK_PROJECTS).toEqual([
    "apps/renderer",
    "apps/desktop",
    "apps/site",
    "packages/library",
    "packages/jobs",
    "packages/ingestion",
    "packages/signal",
    "tools",
    "extension",
    "benchmarks",
  ]);
  expect(argumentsForRenderer).toContain("--incremental");
  expect(argumentsForRenderer).toContain("--noEmit");
  expect(argumentsForRenderer[5]).toContain(join(".artifacts", "typecheck"));

  const packageJson = readFileSync(join(repository, "package.json"), "utf8");
  const coldScript = TYPECHECK_PROJECTS.map((project) => `tsc-rs -p ${project} --noEmit`).join(
    " && ",
  );
  expect(packageJson).toContain(`"typecheck": "${coldScript}"`);
  expect(packageJson).not.toContain(`${coldScript} --incremental`);
  expect(readFileSync(join(repository, ".github", "workflows", "checks.yml"), "utf8")).toContain(
    "run: bun run typecheck",
  );
});

test("a warm cache still reports an error in the edited file and in a downstream project", async () => {
  const root = fixture();
  try {
    expect((await run(root)).code).toBe(0);
    for (const project of ["base", "app"]) {
      const buildInfo = join(root, "state", `${project}.tsbuildinfo`);
      expect(existsSync(buildInfo)).toBe(true);
      expect(statSync(buildInfo).size).toBeGreaterThan(0);
    }
    expect((await run(root)).code).toBe(0);

    write(
      join(root, "base", "src", "util.ts"),
      'export const value = 1;\nconst broken: number = "text";\nexport { broken };\n',
    );
    const direct = await run(root);
    expect(direct.code).not.toBe(0);
    expect(direct.output).toContain("util.ts");

    write(join(root, "base", "src", "util.ts"), "export const value = 1;\n");
    expect((await run(root)).code).toBe(0);
    write(join(root, "base", "src", "util.ts"), 'export const value = "text";\n');
    const downstream = await run(root);
    expect(downstream.code).not.toBe(0);
    expect(downstream.output).toContain("use.ts");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}, 20_000);

test("a tsconfig change invalidates the warm cache", async () => {
  const root = mkdtempSync(join(tmpdir(), "inkling-incremental-tsconfig-"));
  try {
    write(join(root, "tsconfig.json"), tsconfig({ noUnusedLocals: false }));
    write(join(root, "src", "index.ts"), "const unused = 1;\nexport const kept = 2;\n");
    expect((await run(root, ["."])).code).toBe(0);
    expect((await run(root, ["."])).code).toBe(0);

    write(join(root, "tsconfig.json"), tsconfig({ noUnusedLocals: true }));
    const result = await run(root, ["."]);
    expect(result.code).not.toBe(0);
    expect(result.output).toContain("index.ts");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}, 20_000);

test("a dependency type change invalidates the warm cache", async () => {
  const root = mkdtempSync(join(tmpdir(), "inkling-incremental-dependency-"));
  try {
    write(join(root, "tsconfig.json"), tsconfig());
    write(
      join(root, "src", "use.ts"),
      'import { value } from "fixture-dep";\nconst numeric: number = value;\nexport { numeric };\n',
    );
    write(
      join(root, "node_modules", "fixture-dep", "package.json"),
      '{"name":"fixture-dep","version":"1.0.0","main":"./index.js","types":"./index.d.ts"}\n',
    );
    write(join(root, "node_modules", "fixture-dep", "index.js"), "export const value = 1;\n");
    write(
      join(root, "node_modules", "fixture-dep", "index.d.ts"),
      "export declare const value: number;\n",
    );
    expect((await run(root, ["."])).code).toBe(0);
    expect((await run(root, ["."])).code).toBe(0);

    write(
      join(root, "node_modules", "fixture-dep", "package.json"),
      '{"name":"fixture-dep","version":"1.0.1","main":"./index.js","types":"./index.d.ts"}\n',
    );
    write(
      join(root, "node_modules", "fixture-dep", "index.d.ts"),
      "export declare const value: string;\n",
    );
    const result = await run(root, ["."]);
    expect(result.code).not.toBe(0);
    expect(result.output).toContain("use.ts");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}, 20_000);
