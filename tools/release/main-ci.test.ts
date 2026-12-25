import { expect, test } from "bun:test";
import type { GitHub } from "../ci/github.ts";
import { assessMainCi, fetchMainCi } from "./main-ci.ts";

const run = (overrides: object) => ({
  id: 1,
  head_sha: "candidate",
  head_branch: "main",
  event: "push",
  status: "completed",
  conclusion: "success",
  html_url: "https://example.test/run/1",
  ...overrides,
});

test("a successful run for the exact commit on main is enough", () => {
  const assessment = assessMainCi(
    [
      run({ id: 3, conclusion: "failure" }),
      run({ id: 2 }),
      run({ id: 1, head_sha: "other", conclusion: "failure" }),
    ],
    { sha: "candidate", defaultBranch: "main" },
  );
  expect(assessment.result).toBe("success");
  expect(assessment.run?.id).toBe(2);
});

test("runs for another commit, branch or event do not count", () => {
  const runs = [
    run({ head_sha: "other" }),
    run({ head_branch: "topic" }),
    run({ event: "pull_request" }),
    run({ event: "schedule" }),
  ];
  expect(assessMainCi(runs, { sha: "candidate", defaultBranch: "main" }).result).toBe("missing");
});

test("an incomplete exact run means pending", () => {
  const assessment = assessMainCi([run({ status: "in_progress", conclusion: null })], {
    sha: "candidate",
    defaultBranch: "main",
  });
  expect(assessment.result).toBe("pending");
});

test.each(["failure", "cancelled", "skipped", "neutral"])(
  "a completed exact run with conclusion %s cannot be reused",
  (conclusion) => {
    const assessment = assessMainCi([run({ conclusion })], {
      sha: "candidate",
      defaultBranch: "main",
    });
    expect(assessment.result).toBe("failure");
  },
);

test("fetching assesses the workflow runs for the exact head", async () => {
  const api: GitHub = {
    get: async <T>(path: string) => {
      expect(path).toBe(
        "repos/{owner}/{repo}/actions/workflows/ci.yml/runs?head_sha=candidate&per_page=100",
      );
      return { workflow_runs: [run({ status: "completed", conclusion: "success" })] } as T;
    },
    list: async () => [],
    send: async () => {},
  };
  const assessment = await fetchMainCi(api, { sha: "candidate", defaultBranch: "main" });
  expect(assessment.result).toBe("success");
});
