// Fast pre-push subset of CI for what this branch changed. `bun run check` is the full mirror.
// Usage: bun run check:changed [base-ref]  (default: merge-base with origin/main)

import { existsSync } from "node:fs";
import { companionCheckCommand } from "./companion.ts";

const CODE = /\.[cm]?[jt]sx?$/;
const FORMATTABLE = /\.(?:[cm]?[jt]sx?|jsonc?|toml|css|html)$/;
const TSCONFIG = /(?:^|\/)tsconfig[^/]*\.json$/;
const TEST_FILE = /\.test\.[jt]sx?$/;
const LINT_CONFIG = [".oxlintrc.json", ".oxfmtrc.json"];
const RUST_DISCOVERY_FILES = new Set([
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
  ".gitattributes",
]);

export type CheckStep = { name: string; cmd: string[] };

function normalized(files: string[]) {
  return [
    ...new Set(
      files.map((file) => file.replaceAll("\\", "/").replace(/^\.\//, "")).filter(Boolean),
    ),
  ];
}

export function planChecks(touchedInput: string[], changedInput: string[]): CheckStep[] {
  const touched = normalized(touchedInput);
  const changed = normalized(changedInput);
  const code = changed.filter((file) => CODE.test(file));
  // A deleted module can break its importers, so deletions still trigger knip and typecheck.
  // The root typecheck covers every workspace, the extension and the benchmarks.
  const codeTouched = touched.some((file) => CODE.test(file));
  const tests = new Set<string>();
  // Existing paths run exactly; stems are Bun filters that find a sibling .test.ts or .test.tsx.
  for (const file of code) {
    if (TEST_FILE.test(file)) tests.add(`./${file}`);
    else tests.add(`${file.replace(CODE, "")}.test`);
  }
  if (touched.some((file) => file.startsWith("apps/") || file.startsWith("packages/")))
    tests.add("./tools/repo/boundaries.test.ts");
  // The feature map names every command and control, so a new one fails until the map has it.
  if (
    touched.some(
      (file) =>
        file.startsWith(".agents/skills/") ||
        file.startsWith(".claude/skills/") ||
        /^packages\/contracts\/src\/(?:controls|shortcuts)\.ts$/.test(file),
    )
  )
    tests.add("./tools/dev/verify-inkling.test.ts");
  if (touched.some((file) => file.startsWith(".github/workflows/")))
    tests.add("./tools/repo/workflows.test.ts");
  const lintAll = touched.some(
    (file) => LINT_CONFIG.includes(file) || file.startsWith("tools/oxlint-plugin/"),
  );
  if (touched.some((file) => file.startsWith("tools/oxlint-plugin/")))
    tests.add("tools/oxlint-plugin/rules.test");
  const companion = touched.some(
    (file) =>
      file.startsWith("apps/companion/") ||
      file === "build/icon.png" ||
      file.startsWith("apps/desktop/src/capture/") ||
      file === "packages/contracts/src/capture.ts" ||
      file.startsWith("packages/contracts/fixtures/capture/") ||
      file.startsWith("packages/contracts/fixtures/inbox/") ||
      file === "tools/repo/companion.ts" ||
      file === "tools/repo/dist.ts" ||
      file.startsWith(".cargo/") ||
      RUST_DISCOVERY_FILES.has(file),
  );

  // The Rust port, and what it mirrors: the socket protocol and the reads it answers.
  const libraryService = touched.some(
    (file) =>
      file.startsWith("apps/library-service/") ||
      file.startsWith("tools/contract/") ||
      file === "tools/repo/library-service.ts" ||
      file === "packages/rpc-electron/src/socket-port.ts" ||
      file.startsWith("apps/desktop/src/service/") ||
      file.startsWith("apps/desktop/src/capture/") ||
      file.startsWith("packages/library/src/storage/") ||
      file === "packages/ingestion/src/x-post-card.ts" ||
      /^packages\/contracts\/src\/(?:jobs|library|models)\.ts$/.test(file) ||
      file.startsWith(".cargo/") ||
      RUST_DISCOVERY_FILES.has(file),
  );
  const installer = touched.some(
    (file) =>
      file.startsWith("apps/installer/") ||
      file.startsWith(".cargo/") ||
      RUST_DISCOVERY_FILES.has(file),
  );

  const touches = (...names: string[]) =>
    touched.some((file) => names.includes(file) || TSCONFIG.test(file));
  const steps: CheckStep[] = [];
  // Ignore patterns can leave oxlint or oxfmt with no targets; that must not fail the run.
  if (lintAll) steps.push({ name: "lint", cmd: ["bun", "run", "lint"] });
  else if (code.length) {
    steps.push({
      name: "oxlint",
      cmd: [
        "bun",
        "x",
        "oxlint",
        "--report-unused-disable-directives",
        "--no-error-on-unmatched-pattern",
        ...code,
      ],
    });
  }
  const formattable = changed.filter((file) => FORMATTABLE.test(file));
  if (!lintAll && formattable.length) {
    steps.push({
      name: "oxfmt",
      cmd: ["bun", "x", "oxfmt", "--check", "--no-error-on-unmatched-pattern", ...formattable],
    });
  }
  if (tests.size)
    steps.push({
      name: "test",
      cmd: ["bun", "test", "--pass-with-no-tests", ...[...tests].sort()],
    });
  const crates = [companion && "companion", installer && "installer"] as const;
  for (const crate of crates) {
    if (!crate) continue;
    for (const command of ["fmt", "clippy", "test"] as const)
      steps.push({
        name: `cargo ${command}${crate === "installer" ? " installer" : ""}`,
        cmd: companionCheckCommand(command, process.platform, process.arch, crate),
      });
  }
  if (libraryService)
    steps.push({ name: "rust library service", cmd: ["bun", "tools/repo/library-service.ts"] });
  if (touched.some((file) => /\.md$/.test(file) || file === "t3.json" || file === "package.json"))
    steps.push({ name: "command-refs", cmd: ["bun", "tools/repo/command-refs.ts"] });
  if (codeTouched || touches("package.json", "knip.json")) {
    steps.push({ name: "knip", cmd: ["bun", "run", "knip"] });
  }
  if (codeTouched || touches("package.json")) {
    steps.push({ name: "typecheck", cmd: ["bun", "tools/repo/typecheck-incremental.ts"] });
  }
  return steps;
}

async function git(...args: string[]) {
  const proc = Bun.spawn(["git", ...args], { stdout: "pipe", stderr: "ignore" });
  const [out, code] = await Promise.all([new Response(proc.stdout).text(), proc.exited]);
  return { out: out.trim(), code };
}

function lines(text: string) {
  return text ? text.split(/\r?\n/) : [];
}

async function main() {
  const mergeBase = await git("merge-base", "HEAD", Bun.argv[2] ?? "origin/main");
  if (mergeBase.code !== 0 || !mergeBase.out) {
    console.error("No merge base found. Run `git fetch origin` or pass a ref.");
    process.exit(1);
  }

  const [diff, untracked] = await Promise.all([
    git("diff", "--name-only", "--no-renames", mergeBase.out),
    git("ls-files", "--others", "--exclude-standard"),
  ]);
  const touched = [...new Set([...lines(diff.out), ...lines(untracked.out)])].map((file) =>
    file.replaceAll("\\", "/"),
  );
  const changed = touched.filter((file) => existsSync(file));

  if (touched.length === 0) {
    console.log("No changes to check.");
    process.exit(0);
  }

  const steps = planChecks(touched, changed);
  if (steps.length === 0) console.log("No checks apply to these files.");

  const results = await Promise.all(
    steps.map(async ({ name, cmd }) => {
      const proc = Bun.spawn(cmd, { stdout: "pipe", stderr: "pipe" });
      const [out, err, exit] = await Promise.all([
        new Response(proc.stdout).text(),
        new Response(proc.stderr).text(),
        proc.exited,
      ]);
      console.log(`\n=== ${name} ${exit === 0 ? "ok" : "FAILED"} ===\n${(out + err).trim()}`);
      return { name, ok: exit === 0 };
    }),
  );

  console.log(`\n${changed.length} changed file(s)`);
  for (const { name, ok } of results) console.log(`${ok ? "PASS" : "FAIL"} ${name}`);
  process.exit(results.every((result) => result.ok) ? 0 : 1);
}

if (import.meta.main) await main();
