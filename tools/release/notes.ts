// Generated release notes start at GitHub's previous release of any kind, so a stable's notes
// would start at the nightly it promotes and list nothing. They start at the previous published
// release on the same channel instead.
import { env, gh, setOutputs } from "../ci/github.ts";

type Release = { tag_name: string; draft: boolean };

const RELEASE_TAG = /^v(\d+)\.(\d+)\.(\d+)(?:-nightly\.(\d+)\.(\d+))?$/;

function parse(tag: string) {
  const match = RELEASE_TAG.exec(tag);
  if (!match) return undefined;
  const [, major, minor, patch, date, run] = match;
  const order = [major, minor, patch, date, run].filter((part) => part !== undefined).map(Number);
  return { channel: date === undefined ? "stable" : "nightly", order };
}

const before = (a: number[], b: number[]) => {
  const index = a.findIndex((part, i) => part !== b[i]);
  return index !== -1 && a[index]! < b[index]!;
};

/** The newest published release on `tag`'s channel that is older than `tag`, if any. */
export function previousReleaseTag(tag: string, releases: Release[]) {
  const current = parse(tag);
  if (!current) throw new Error(`Cannot read the release channel of ${tag}.`);
  let previous: { tag: string; order: number[] } | undefined;
  for (const release of releases) {
    const parsed = parse(release.tag_name);
    if (release.draft || parsed?.channel !== current.channel) continue;
    if (!before(parsed.order, current.order)) continue;
    if (!previous || before(previous.order, parsed.order))
      previous = { tag: release.tag_name, order: parsed.order };
  }
  return previous?.tag;
}

if (import.meta.main) {
  const tag = env("RELEASE_TAG");
  const releases = await gh.list<Release>("repos/{owner}/{repo}/releases?per_page=100");
  const start = previousReleaseTag(tag, releases);
  console.log(start ? `Notes for ${tag} start at ${start}.` : `${tag} is its channel's first.`);
  await setOutputs({ start_tag: start ?? "" });
}
