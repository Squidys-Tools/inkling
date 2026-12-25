import { expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";

type Step = { name?: string; uses?: string; with?: Record<string, unknown> };
type Job = {
  if?: string;
  needs?: string | string[];
  outputs?: Record<string, string>;
  steps?: Step[];
  uses?: string;
  with?: Record<string, unknown>;
};
type Workflow = { on: unknown; jobs: Record<string, Job> };

const directory = resolve(import.meta.dir, "../../.github/workflows");
const workflows = readdirSync(directory)
  .filter((name) => name.endsWith(".yml"))
  .map((name) => ({
    name,
    workflow: Bun.YAML.parse(readFileSync(join(directory, name), "utf8")) as Workflow,
  }));
const jobs = workflows.flatMap(({ name, workflow }) =>
  Object.entries(workflow.jobs).map(([id, job]) => ({ at: `${name}, job ${id}`, workflow, job })),
);

/**
 * upload-artifact searches from the last folder before a wildcard and skips every hidden file or
 * folder it meets, that first one included, so such a pattern uploads nothing.
 */
const findsNothing = (pattern: string) => {
  const parts = pattern.replaceAll(/\$\{\{.*?\}\}/gu, "expression").split("/");
  const wildcard = parts.findIndex((part) => /[*?[]/u.test(part));
  const from = wildcard < 0 ? parts.length - 1 : Math.max(0, wildcard - 1);
  return parts.slice(from).some((part) => /^\.[^./]/u.test(part));
};

test("upload-artifact patterns that start in or cross a hidden folder are recognised", () => {
  expect(findsNothing(".artifacts/inkling-app-*.tgz")).toBe(true);
  expect(findsNothing(".artifacts")).toBe(true);
  expect(findsNothing("dist/**/.cache/*.json")).toBe(true);
  expect(findsNothing(".artifacts/npm-package/inkling-app-*.tgz")).toBe(false);
  expect(findsNothing(".artifacts/electron/linux-unpacked")).toBe(false);
  expect(findsNothing("${{ matrix.app }}")).toBe(false);
  expect(findsNothing("./dist/*.zip")).toBe(false);
});

test("no artifact upload searches a hidden folder", () => {
  const empty = jobs.flatMap(({ at, job }) =>
    (job.steps ?? []).flatMap((step) => {
      if (!step.uses?.startsWith("actions/upload-artifact@")) return [];
      // An input reaches the action as text, so a quoted "true" counts too.
      if (String(step.with?.["include-hidden-files"]) === "true") return [];
      return String(step.with?.path)
        .split("\n")
        .map((line) => line.trim())
        .filter((line) => line && !line.startsWith("!") && findsNothing(line))
        .map((line) => `${at}: ${line} uploads nothing; put the files in a folder of their own`);
    }),
  );
  expect(empty).toEqual([]);
});

const onPullRequest = ({ on }: Workflow) =>
  on === "pull_request" ||
  (Array.isArray(on) && on.includes("pull_request")) ||
  (typeof on === "object" && on !== null && "pull_request" in on);

// GitHub hands neither a fork's PR nor Dependabot's the repository's secrets, so a job that
// needs one can only fail there, and a check that always fails hides the one that matters.
test("a pull request job that reads a secret skips Dependabot and forks", () => {
  const failing = jobs
    .filter(({ workflow, job }) => {
      if (!onPullRequest(workflow) || !/\$\{\{\s*secrets\./u.test(JSON.stringify(job)))
        return false;
      const condition = job.if ?? "";
      return !(
        condition.includes("github.actor != 'dependabot[bot]'") &&
        condition.includes("head.repo.full_name == github.repository")
      );
    })
    .map(
      ({ at }) =>
        `${at}: skip runs that get no secrets, as the deploy job in site-preview.yml does`,
    );
  expect(failing).toEqual([]);
});

const matchesSimplePattern = (pattern: string, file: string) => {
  const body = pattern.startsWith("!") ? pattern.slice(1) : pattern;
  if (body.endsWith("/**")) return file.startsWith(body.slice(0, -3));
  return file === body;
};

// The companion filter uses only exact paths and trailing directory globs. Exclusions are final
// under dorny/paths-filter's some-with-excludes mode.
const matchesSomeWithExcludes = (patterns: string[], file: string) => {
  const included = patterns.some(
    (pattern) => !pattern.startsWith("!") && matchesSimplePattern(pattern, file),
  );
  const excluded = patterns.some(
    (pattern) => pattern.startsWith("!") && matchesSimplePattern(pattern, file),
  );
  return included && !excluded;
};

test("the Rust companion gate covers what the companion build reads and nothing broad", () => {
  const ci = workflows.find(({ name }) => name === "ci.yml")?.workflow;
  const checks = workflows.find(({ name }) => name === "checks.yml")?.workflow;
  expect(ci).toBeDefined();
  expect(checks).toBeDefined();
  const filterStep = ci?.jobs.changes.steps?.find((step) =>
    step.uses?.startsWith("dorny/paths-filter@"),
  );
  const filters = Bun.YAML.parse(String(filterStep?.with?.filters)) as Record<string, string[]>;
  const companion = filters.companion;
  expect(Array.isArray(companion)).toBe(true);

  for (const file of [
    "apps/companion/src/main.rs",
    "apps/companion/Cargo.lock",
    "apps/companion/rust-toolchain.toml",
    "apps/installer/src/main.rs",
    "apps/installer/Cargo.lock",
    "apps/installer/rust-toolchain.toml",
    "build/icon.png",
    "Cargo.toml",
    "Cargo.lock",
    "apps/Cargo.toml",
    "apps/Cargo.lock",
    "rust-toolchain",
    "rust-toolchain.toml",
    "rustfmt.toml",
    ".rustfmt.toml",
    "apps/rustfmt.toml",
    "apps/.rustfmt.toml",
    "clippy.toml",
    ".clippy.toml",
    "apps/clippy.toml",
    "apps/.clippy.toml",
    ".cargo/config.toml",
    ".gitattributes",
    ".github/workflows/ci.yml",
    ".github/workflows/checks.yml",
  ]) {
    expect(matchesSomeWithExcludes(companion, file)).toBe(true);
  }
  for (const file of [
    "apps/desktop/src/capture/payload.ts",
    "packages/contracts/src/capture.ts",
    "packages/library/src/storage/rows.ts",
    "tools/repo/companion.ts",
    "package.json",
    ".github/workflows/package.yml",
  ]) {
    expect(matchesSomeWithExcludes(companion, file)).toBe(false);
  }

  expect(ci?.jobs.changes.outputs?.companion).toBe(
    "${{ github.event_name != 'pull_request' || steps.filter.outputs.companion == 'true' }}",
  );
  expect(ci?.jobs.checks.if).toBe(
    "github.event_name != 'schedule' && (needs.changes.outputs.code == 'true' || needs.changes.outputs.companion == 'true' || needs.changes.outputs.library_service == 'true')",
  );
  expect(ci?.jobs.checks.with?.companion).toBe("${{ needs.changes.outputs.companion == 'true' }}");
  expect(checks?.jobs.companion.if).toBe("inputs.companion");

  const callable = checks?.on as {
    workflow_call?: { inputs?: Record<string, { default?: unknown }> };
  };
  expect(callable.workflow_call?.inputs?.companion.default).toBe(true);
  for (const { name, workflow } of workflows) {
    for (const [id, job] of Object.entries(workflow.jobs)) {
      if (job.uses !== "./.github/workflows/checks.yml") continue;
      if (name === "ci.yml" && id === "checks") continue;
      expect(job.with?.companion ?? true).toBe(true);
    }
  }
});

test("the Rust library-service gate covers what the comparison reads and nothing broad", () => {
  const ci = workflows.find(({ name }) => name === "ci.yml")?.workflow;
  const checks = workflows.find(({ name }) => name === "checks.yml")?.workflow;
  expect(ci).toBeDefined();
  expect(checks).toBeDefined();
  const filterStep = ci?.jobs.changes.steps?.find((step) =>
    step.uses?.startsWith("dorny/paths-filter@"),
  );
  const filters = Bun.YAML.parse(String(filterStep?.with?.filters)) as Record<string, string[]>;
  const libraryService = filters.library_service;
  expect(Array.isArray(libraryService)).toBe(true);

  for (const file of [
    "apps/library-service/src/cards.rs",
    "apps/library-service/Cargo.lock",
    "apps/desktop/src/capture/server.ts",
    "apps/desktop/src/library-client.ts",
    "apps/desktop/src/service/intake.ts",
    "apps/renderer/src/library/preview/seed-data.ts",
    "apps/renderer/src/library/preview/project-seed.ts",
    "apps/renderer/src/library/preview/seed-extended.ts",
    "apps/renderer/src/library/preview/seed-demo/photo.webp",
    "packages/contracts/src/library.ts",
    "packages/ingestion/src/article.ts",
    "packages/jobs/src/handlers.ts",
    "packages/library/src/storage/rows.ts",
    "packages/rpc-electron/src/server.ts",
    "tools/contract/rust-library.test.ts",
    "tools/dev/seeded-library.ts",
    "tools/repo/library-service.ts",
    "tools/repo/companion.ts",
    "package.json",
    "bun.lock",
    ".bun-version",
    "bunfig.toml",
    "patches/onnxruntime-node.patch",
    "Cargo.toml",
    "Cargo.lock",
    "apps/Cargo.toml",
    "apps/Cargo.lock",
    "rust-toolchain",
    "rust-toolchain.toml",
    "rustfmt.toml",
    ".rustfmt.toml",
    "apps/rustfmt.toml",
    "apps/.rustfmt.toml",
    "clippy.toml",
    ".clippy.toml",
    "apps/clippy.toml",
    "apps/.clippy.toml",
    ".cargo/config.toml",
    ".gitattributes",
    ".github/workflows/ci.yml",
    ".github/workflows/checks.yml",
  ]) {
    expect(matchesSomeWithExcludes(libraryService, file)).toBe(true);
  }
  for (const file of [
    "apps/renderer/src/libraryView/Grid.tsx",
    "apps/renderer/src/library/preview/client.ts",
    "apps/renderer/src/library/preview/seed.ts",
    "apps/desktop/src/main.ts",
    "apps/companion/src/main.rs",
    "apps/installer/src/main.rs",
    "apps/site/src/pages/index.astro",
    "packages/signal/src/serve.ts",
    "packages/ui/src/button.tsx",
    "extension/src/background.ts",
    "benchmarks/manifest.json",
    "tools/smoke/gl-paint.ts",
    ".github/workflows/package.yml",
  ]) {
    expect(matchesSomeWithExcludes(libraryService, file)).toBe(false);
  }

  expect(ci?.jobs.changes.outputs?.library_service).toBe(
    "${{ github.event_name != 'pull_request' || steps.filter.outputs.library_service == 'true' }}",
  );
  expect(ci?.jobs.checks.with?.library_service).toBe(
    "${{ needs.changes.outputs.library_service == 'true' }}",
  );
  expect(checks?.jobs["library-service"].if).toBe("inputs.library_service");

  const callable = checks?.on as {
    workflow_call?: { inputs?: Record<string, { default?: unknown }> };
  };
  expect(callable.workflow_call?.inputs?.library_service.default).toBe(true);
  for (const { name, workflow } of workflows) {
    for (const [id, job] of Object.entries(workflow.jobs)) {
      if (job.uses !== "./.github/workflows/checks.yml") continue;
      if (name === "ci.yml" && id === "checks") continue;
      expect(job.with?.library_service ?? true).toBe(true);
    }
  }
});
