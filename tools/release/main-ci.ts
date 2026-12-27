// Checks whether the exact commit a stable or nightly release ships has passed the CI workflow
// on main. A green result lets Release reuse it; every other result falls back to Release's own checks.
import { env, gh, setOutputs, type GitHub } from "../ci/github.ts";

type WorkflowRun = {
  id: number;
  head_sha: string;
  head_branch: string | null;
  event: string;
  status: string | null;
  conclusion: string | null;
  html_url: string;
};

export type MainCiAssessment = {
  result: "success" | "pending" | "failure" | "missing";
  run?: WorkflowRun;
};

// CI's weekly schedule is a CodeQL-only run, so it can never stand in for the commit's checks.
const CI_EVENTS = new Set(["push", "workflow_dispatch"]);

export function assessMainCi(
  runs: WorkflowRun[],
  { sha, defaultBranch }: { sha: string; defaultBranch: string },
): MainCiAssessment {
  const matches = runs.filter(
    (run) => run.head_sha === sha && run.head_branch === defaultBranch && CI_EVENTS.has(run.event),
  );
  const successful = matches.find(
    (run) => run.status === "completed" && run.conclusion === "success",
  );
  if (successful) return { result: "success", run: successful };
  if (matches.some((run) => run.status !== "completed"))
    return { result: "pending", run: matches[0] };
  if (matches.length > 0) return { result: "failure", run: matches[0] };
  return { result: "missing" };
}

export async function fetchMainCi(
  api: GitHub,
  { sha, defaultBranch }: { sha: string; defaultBranch: string },
): Promise<MainCiAssessment> {
  const response = await api.get<{ workflow_runs: WorkflowRun[] }>(
    `repos/{owner}/{repo}/actions/workflows/ci.yml/runs?head_sha=${sha}&per_page=100`,
  );
  return assessMainCi(response.workflow_runs, { sha, defaultBranch });
}

if (import.meta.main) {
  const sha = env("RELEASE_COMMIT");
  const defaultBranch = env("DEFAULT_BRANCH");
  const assessment = await fetchMainCi(gh, { sha, defaultBranch });
  const runId = assessment.run ? String(assessment.run.id) : "";
  const runUrl = assessment.run?.html_url ?? "";
  await setOutputs({ main_ci: assessment.result, run_id: runId, run_url: runUrl });
  if (assessment.result === "success") {
    console.log(`Main CI passed for ${sha}: ${runUrl}`);
  } else {
    const detail = assessment.run
      ? `${assessment.run.html_url} is ${assessment.run.conclusion ?? assessment.run.status}`
      : "no run for that commit on main was found";
    console.log(
      `Main CI is not reusable for ${sha} (${assessment.result}; ${detail}); Release runs the checks itself.`,
    );
  }
}
