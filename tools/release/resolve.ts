// Picks the commit and channel a Release run builds, and whether a nightly ships.
// Nightlies and tag pushes build the triggering commit. A dispatched stable builds the latest
// published nightly's commit, so stable only ships a build nightly users already ran.
import { env, gh, setOutputs, type GitHub } from "../ci/github.ts";

type Channel = "stable" | "nightly" | "preview";
type Release = { tag_name: string; draft: boolean; published_at: string | null };
type PublishedNightly = Release & { published_at: string };
type Comparison = { status: "ahead" | "behind" | "identical" | "diverged" };

export type Trigger = {
  event: string;
  ref: string;
  sha: string;
  defaultBranch: string;
  dispatchChannel?: string;
  /** The PAUSE_NIGHTLY repository variable. */
  nightlyPaused?: boolean;
};

// Every check, from a merge, the timer or a dispatch, ships its commit once this long has passed
// since the last nightly and main has moved past it. The wait timer on the `nightly-gap`
// environment is the same six hours; change the two together.
export const MINIMUM_NIGHTLY_GAP_MS = 6 * 60 * 60 * 1000;
export const NIGHTLY_TAG = /^v(\d+\.\d+\.\d+)-nightly\./;

const compare = (api: GitHub, base: string, head: string) =>
  api.get<Comparison>(`repos/{owner}/{repo}/compare/${base}...${head}?per_page=1`);

async function assertOnDefaultBranch(api: GitHub, sha: string, defaultBranch: string) {
  const { status } = await compare(api, sha, defaultBranch);
  if (status !== "ahead" && status !== "identical")
    throw new Error(`Release commit ${sha} is not contained in ${defaultBranch} (${status}).`);
}

const isPublishedNightly = (release: Release): release is PublishedNightly =>
  !release.draft && release.published_at !== null && NIGHTLY_TAG.test(release.tag_name);

/** The published nightly with the newest publish time. */
export async function latestNightly(api: GitHub) {
  const releases = await api.list<Release>("repos/{owner}/{repo}/releases?per_page=100");
  return releases
    .filter(isPublishedNightly)
    .sort((a, b) => Date.parse(b.published_at) - Date.parse(a.published_at))[0];
}

async function nightlyDue(api: GitHub, trigger: Trigger, now: number) {
  if (trigger.nightlyPaused) {
    console.log("Nightlies are paused by the PAUSE_NIGHTLY repository variable.");
    return false;
  }
  const last = await latestNightly(api);
  if (!last) return true;
  const age = now - Date.parse(last.published_at);
  if (age < MINIMUM_NIGHTLY_GAP_MS) {
    console.log(`${last.tag_name} published ${Math.round(age / 60_000)} minutes ago.`);
    return false;
  }
  const { status } = await compare(api, last.tag_name, trigger.sha);
  console.log(`${trigger.sha} is ${status} relative to ${last.tag_name}.`);
  return status === "ahead";
}

function channelOf(trigger: Trigger): Channel {
  if (trigger.event === "schedule" || trigger.event === "workflow_run") return "nightly";
  // Only a tag push is a stable release; a merge to main or its CI completion checks for a nightly.
  if (trigger.event === "push" && !trigger.ref.startsWith("refs/tags/")) return "nightly";
  if (trigger.event !== "workflow_dispatch") return "stable";
  const channel = trigger.dispatchChannel || "preview";
  if (channel !== "stable" && channel !== "nightly" && channel !== "preview")
    throw new Error(`Unsupported release channel: ${channel}`);
  return channel;
}

export async function resolveRelease(api: GitHub, trigger: Trigger, now = Date.now()) {
  const channel = channelOf(trigger);
  const result = { channel, ref: trigger.sha, due: true, nightlyVersion: "" };
  if (channel === "preview") return result;

  if (
    trigger.event === "workflow_dispatch" &&
    trigger.ref !== `refs/heads/${trigger.defaultBranch}`
  )
    throw new Error(
      `${channel} releases must be dispatched from ${trigger.defaultBranch}; selected ${trigger.ref}. Use the preview channel for branch builds.`,
    );
  await assertOnDefaultBranch(api, trigger.sha, trigger.defaultBranch);

  if (channel === "nightly") return { ...result, due: await nightlyDue(api, trigger, now) };
  if (trigger.event !== "workflow_dispatch") return result;

  const nightly = await latestNightly(api);
  if (!nightly)
    throw new Error("No published nightly found. Stable releases build the latest nightly commit.");
  const { sha } = await api.get<{ sha: string }>(
    `repos/{owner}/{repo}/commits/${nightly.tag_name}`,
  );
  await assertOnDefaultBranch(api, sha, trigger.defaultBranch);
  console.log(`Stable builds ${sha}, the commit ${nightly.tag_name} shipped.`);
  return { ...result, ref: sha, nightlyVersion: NIGHTLY_TAG.exec(nightly.tag_name)![1]! };
}

if (import.meta.main) {
  const { channel, ref, due, nightlyVersion } = await resolveRelease(gh, {
    event: env("GITHUB_EVENT_NAME"),
    ref: env("GITHUB_REF"),
    sha: env("TRIGGER_SHA"),
    defaultBranch: env("DEFAULT_BRANCH"),
    dispatchChannel: process.env.DISPATCH_CHANNEL,
    nightlyPaused: process.env.PAUSE_NIGHTLY === "true",
  });
  await setOutputs({ channel, ref, due: String(due), nightly_version: nightlyVersion });
}
