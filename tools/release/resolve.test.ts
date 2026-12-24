import { expect, test } from "bun:test";
import type { GitHub } from "../ci/github.ts";
import { resolveRelease, type Trigger } from "./resolve.ts";

const nightly = (published_at: string, tag_name = "v0.1.1-nightly.20261103.14") => ({
  tag_name,
  draft: false,
  published_at,
});

function github(releases: object[], statuses: Record<string, string> = {}): GitHub {
  return {
    list: async <T>() => releases as T[],
    get: async <T>(path: string) => {
      const compare = /compare\/(.+)\?/.exec(path);
      if (compare) return { status: statuses[compare[1]!] ?? "ahead" } as T;
      if (path.endsWith("/commits/v0.1.1-nightly.20261103.14")) return { sha: "nightly-sha" } as T;
      throw new Error(`unexpected ${path}`);
    },
    send: async () => {},
  };
}

const trigger = (overrides: Partial<Trigger>): Trigger => ({
  event: "schedule",
  ref: "refs/heads/main",
  sha: "candidate",
  defaultBranch: "main",
  ...overrides,
});

// The last nightly published at 05:12 UTC; the gap ends six hours later, at 11:12.
const LAST = "2026-11-04T05:12:00Z";
const nightlyGate: [string, string, object[], string, boolean, Partial<Trigger>?][] = [
  ["no nightly published yet", "2026-11-04T05:08:00Z", [], "ahead", true],
  [
    "due: the gap has passed and main moved",
    "2026-11-04T11:38:00Z",
    [nightly(LAST)],
    "ahead",
    true,
  ],
  [
    "due on the next tick after dropped ones, with no fixed slot",
    "2026-11-05T02:08:00Z",
    [nightly(LAST)],
    "ahead",
    true,
  ],
  ["too soon: one minute inside the gap", "2026-11-04T11:11:00Z", [nightly(LAST)], "ahead", false],
  [
    "unchanged: main is where the last nightly was",
    "2026-11-04T13:08:00Z",
    [nightly(LAST)],
    "identical",
    false,
  ],
  ["main is behind the last nightly", "2026-11-04T13:08:00Z", [nightly(LAST)], "behind", false],
  [
    "paused, though due",
    "2026-11-04T13:08:00Z",
    [nightly(LAST)],
    "ahead",
    false,
    { nightlyPaused: true },
  ],
  [
    "paused with no nightly yet",
    "2026-11-04T13:08:00Z",
    [],
    "ahead",
    false,
    { nightlyPaused: true },
  ],
  [
    "a merge once the gap has passed",
    "2026-11-04T11:38:00Z",
    [nightly(LAST)],
    "ahead",
    true,
    { event: "push" },
  ],
  [
    "a merge inside the gap",
    "2026-11-04T11:11:00Z",
    [nightly(LAST)],
    "ahead",
    false,
    { event: "push" },
  ],
  [
    "the CI completion for a merge",
    "2026-11-04T11:38:00Z",
    [nightly(LAST)],
    "ahead",
    true,
    { event: "workflow_run" },
  ],
  [
    "a merge that waited in the queue while a nightly shipped it",
    "2026-11-04T13:08:00Z",
    [nightly(LAST)],
    "identical",
    false,
    { event: "push" },
  ],
  [
    "a merge while paused",
    "2026-11-04T13:08:00Z",
    [nightly(LAST)],
    "ahead",
    false,
    { event: "push", nightlyPaused: true },
  ],
  [
    "a dispatched nightly inside the gap",
    "2026-11-04T08:00:00Z",
    [nightly(LAST)],
    "ahead",
    false,
    { event: "workflow_dispatch", dispatchChannel: "nightly" },
  ],
  [
    "a dispatched nightly with main unchanged",
    "2026-11-04T13:08:00Z",
    [nightly(LAST)],
    "identical",
    false,
    { event: "workflow_dispatch", dispatchChannel: "nightly" },
  ],
  [
    "a dispatched nightly that is due",
    "2026-11-04T13:08:00Z",
    [nightly(LAST)],
    "ahead",
    true,
    { event: "workflow_dispatch", dispatchChannel: "nightly" },
  ],
  [
    "the newest publish wins, and drafts and stables do not count",
    "2026-11-04T13:08:00Z",
    [
      nightly("2026-11-04T05:12:00Z"),
      nightly("2026-11-03T21:10:00Z", "v0.1.1-nightly.20261103.13"),
      { ...nightly("2026-11-04T13:01:00Z", "v0.1.2-nightly.20261104.3"), draft: true },
      { tag_name: "v0.1.1", draft: false, published_at: "2026-11-04T13:02:00Z" },
    ],
    "ahead",
    true,
  ],
];

test.each(nightlyGate)(
  "nightly gate: %s",
  async (_name, now, releases, status, due, overrides = {}) => {
    // Only the newest nightly's comparison is stubbed; any other base fails the "ahead" lookup.
    const api = github(releases, {
      "v0.1.1-nightly.20261103.14...candidate": status,
      "v0.1.1-nightly.20261103.13...candidate": "diverged",
    });
    const result = await resolveRelease(api, trigger(overrides), Date.parse(now));
    expect(result).toEqual({ channel: "nightly", ref: "candidate", due, nightlyVersion: "" });
  },
);

test("a dispatched stable builds the latest nightly's commit at its previewed version", async () => {
  const api = github([nightly("2026-11-03T21:10:00Z")]);
  const result = await resolveRelease(
    api,
    trigger({ event: "workflow_dispatch", dispatchChannel: "stable" }),
  );
  expect(result).toEqual({
    channel: "stable",
    ref: "nightly-sha",
    due: true,
    nightlyVersion: "0.1.1",
  });
});

test("a tag push builds the tagged commit", async () => {
  const result = await resolveRelease(
    github([]),
    trigger({ event: "push", ref: "refs/tags/v0.2.0" }),
  );
  expect(result).toEqual({ channel: "stable", ref: "candidate", due: true, nightlyVersion: "" });
});

test("a preview builds any branch without checking it", async () => {
  const api = github([], { "candidate...main": "diverged" });
  const result = await resolveRelease(
    api,
    trigger({ event: "workflow_dispatch", ref: "refs/heads/topic" }),
  );
  expect(result.channel).toBe("preview");
});

test.each([
  [
    "a nightly dispatched from a branch",
    { dispatchChannel: "nightly", ref: "refs/heads/topic" },
    {},
    /must be dispatched from main/,
  ],
  [
    "a tag on a commit main does not contain",
    { event: "push", ref: "refs/tags/v0.2.0" },
    { "candidate...main": "diverged" },
    /not contained in main/,
  ],
  ["an unknown channel", { dispatchChannel: "beta" }, {}, /Unsupported release channel/],
])("refuses %s", async (_name, overrides, statuses, error) => {
  const api = github([], statuses);
  const run = resolveRelease(api, trigger({ event: "workflow_dispatch", ...overrides }));
  await expect(run).rejects.toThrow(error);
});

test("a stable dispatch with no published nightly fails", async () => {
  const api = github([]);
  const run = resolveRelease(
    api,
    trigger({ event: "workflow_dispatch", dispatchChannel: "stable" }),
  );
  await expect(run).rejects.toThrow(/No published nightly/);
});
