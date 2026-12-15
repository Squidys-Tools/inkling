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

  test("skill changes include the verification skill's tests", () => {
    for (const file of [
      ".agents/skills/verify-inkling/SKILL.md",
      ".claude/skills/verify-inkling/scripts/clean-dev.ts",
    ]) {
      expect(testCommand(planChecks([file], [file]))).toContain(
        "./tools/dev/verify-inkling.test.ts",
      );
    }
  });

  test("a source change asks bun for its sibling test without requiring it to exist", () => {
    const file = "tools/repo/check-changed.ts";
    const command = testCommand(planChecks([file], [file]));
    expect(command).toContain("tools/repo/check-changed.test");
    expect(command).toContain("--pass-with-no-tests");
  });

  test("tear model changes run tear against the changed models", () => {
    const file = "packages/library/src/storage/jobs.tear.ts";
    const steps = planChecks([file], [file]);
    expect(step(steps, "tear")?.cmd).toEqual(["bun", "x", "tear", "test", file, "--runs", "50"]);
  });

  test("production changes run the tear models covering their directory", () => {
    const storage = planChecks(
      ["packages/library/src/storage/jobs.ts"],
      ["packages/library/src/storage/jobs.ts"],
    );
    expect(step(storage, "tear")?.cmd).toEqual([
      "bun",
      "x",
      "tear",
      "test",
      "packages/library/src/storage/items-spaces.tear.ts",
      "packages/library/src/storage/jobs.tear.ts",
      "--runs",
      "50",
    ]);
    const capture = planChecks(
      ["apps/desktop/src/capture/inbox.ts"],
      ["apps/desktop/src/capture/inbox.ts"],
    );
    expect(step(capture, "tear")?.cmd).toEqual([
      "bun",
      "x",
      "tear",
      "test",
      "apps/desktop/src/capture/inbox.tear.ts",
      "--runs",
      "50",
    ]);
  });

  test("production changes outside covered directories run no tear models", () => {
    const file = "apps/renderer/src/main.tsx";
    expect(step(planChecks([file], [file]), "tear")).toBeUndefined();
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
      "apps/desktop/src/capture/payload.ts",
      "packages/contracts/src/capture.ts",
      "packages/contracts/fixtures/capture/utf16-truncation.json",
      "packages/contracts/fixtures/inbox/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.json",
      "tools/repo/companion.ts",
      "tools/repo/dist.ts",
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

  test("unrelated changes do not run the Rust checks", () => {
    const file = "tools/repo/check-changed.ts";
    const steps = planChecks([file], [file]);
    expect(step(steps, "cargo fmt")).toBeUndefined();
    expect(step(steps, "cargo clippy")).toBeUndefined();
    expect(step(steps, "cargo test")).toBeUndefined();
  });
});
