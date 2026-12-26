import { describe, expect, test } from "bun:test";
import { planChecks, type CheckStep } from "./check-changed.ts";

const step = (steps: CheckStep[], name: string) =>
  steps.find((candidate) => candidate.name === name);
const testCommand = (steps: CheckStep[]) => step(steps, "test")?.cmd ?? [];

describe("planChecks", () => {
  test("lint plugin changes run the full lint and the plugin rule tests", () => {
    const file = "tools/oxlint-plugin/rules/no-css-imports.ts";
    const steps = planChecks([file], [file]);
    expect(step(steps, "lint")?.cmd).toEqual(["bun", "run", "lint"]);
    expect(step(steps, "oxlint")).toBeUndefined();
    expect(step(steps, "oxfmt")).toBeUndefined();
    expect(testCommand(steps)).toContain("tools/oxlint-plugin/rules.test");
  });

  test("lint config changes still run the full lint without implying plugin tests", () => {
    const file = ".oxlintrc.json";
    const steps = planChecks([file], [file]);
    expect(step(steps, "lint")?.cmd).toEqual(["bun", "run", "lint"]);
    expect(testCommand(steps)).not.toContain("tools/oxlint-plugin/rules.test");
  });

  test("every app or package change includes the boundary test, including deletions and assets", () => {
    for (const [touched, changed] of [
      ["apps/renderer/src/main.tsx", "apps/renderer/src/main.tsx"],
      ["packages/ui/src/index.ts", "packages/ui/src/index.ts"],
      ["apps/site/public/logo.svg", "apps/site/public/logo.svg"],
      ["packages/contracts/src/index.ts", ""],
    ] as const) {
      const steps = planChecks([touched], changed ? [changed] : []);
      expect(testCommand(steps)).toContain("./tools/repo/boundaries.test.ts");
    }
  });

  test("skill, command and control changes include the verification skill's tests", () => {
    for (const file of [
      ".agents/skills/verify-inkling/SKILL.md",
      ".claude/skills/verify-inkling/scripts/clean-dev.ts",
      "packages/contracts/src/controls.ts",
      "packages/contracts/src/shortcuts.ts",
    ]) {
      expect(testCommand(planChecks([file], [file]))).toContain(
        "./tools/dev/verify-inkling.test.ts",
      );
    }
  });

  test("a workflow change includes the workflow tests", () => {
    const file = ".github/workflows/package.yml";
    expect(testCommand(planChecks([file], [file]))).toContain("./tools/repo/workflows.test.ts");
  });

  test("a source change asks bun for its sibling test without requiring it to exist", () => {
    const file = "tools/repo/check-changed.ts";
    const command = testCommand(planChecks([file], [file]));
    expect(command).toContain("tools/repo/check-changed.test");
    expect(command).toContain("--pass-with-no-tests");
  });

  test("code changes use incremental typechecking only in the local changed-file check", () => {
    const file = "tools/repo/check-changed.ts";
    expect(step(planChecks([file], [file]), "typecheck")?.cmd).toEqual([
      "bun",
      "tools/repo/typecheck-incremental.ts",
    ]);
  });

  test("ordinary code changes keep the targeted lint steps", () => {
    const file = "tools/repo/check-changed.ts";
    const steps = planChecks([file], [file]);
    expect(step(steps, "lint")).toBeUndefined();
    expect(step(steps, "oxlint")?.cmd).toContain(file);
    expect(step(steps, "oxfmt")?.cmd).toContain(file);
  });

  test("companion crate, capture contract, receiver and packaging tool changes run the Rust checks", () => {
    for (const file of [
      "apps/companion/src/main.rs",
      "build/icon.png",
      "apps/desktop/src/capture/payload.ts",
      "packages/contracts/src/capture.ts",
      "packages/contracts/fixtures/capture/utf16-truncation.json",
      "packages/contracts/fixtures/inbox/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.json",
      "tools/repo/companion.ts",
      "tools/repo/dist.ts",
      "Cargo.toml",
      "apps/Cargo.toml",
      "rustfmt.toml",
      "apps/.rustfmt.toml",
      "clippy.toml",
      "apps/.clippy.toml",
      ".cargo/config.toml",
      ".gitattributes",
    ]) {
      const steps = planChecks([file], [file]);
      for (const name of ["cargo fmt", "cargo clippy", "cargo test"]) {
        const command = step(steps, name)?.cmd;
        expect(command?.[0]).toBe("cargo");
        expect(command?.[1]).toMatch(/^\+stable-/);
      }
      expect(step(steps, "cargo clippy")?.cmd).toContain("--locked");
      expect(step(steps, "cargo test")?.cmd).toContain("--locked");
    }
  });

  test("the Rust library service is checked when it or what it mirrors changes", () => {
    for (const file of [
      "apps/library-service/src/cards.rs",
      "packages/library/src/storage/rows.ts",
      "packages/rpc-electron/src/socket-port.ts",
      "packages/contracts/src/models.ts",
      ".cargo/config.toml",
      "rustfmt.toml",
      ".gitattributes",
    ])
      expect(step(planChecks([file], [file]), "rust library service")).toBeDefined();
    const file = "tools/repo/check-changed.ts";
    expect(step(planChecks([file], [file]), "rust library service")).toBeUndefined();
  });

  test("unrelated changes do not run the Rust checks", () => {
    const file = "tools/repo/check-changed.ts";
    const steps = planChecks([file], [file]);
    expect(step(steps, "cargo fmt")).toBeUndefined();
    expect(step(steps, "cargo clippy")).toBeUndefined();
    expect(step(steps, "cargo test")).toBeUndefined();
  });
});
