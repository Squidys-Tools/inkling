import { expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";

type Step = { name?: string; uses?: string; with?: Record<string, unknown> };
type Job = { if?: string; steps?: Step[] };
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
