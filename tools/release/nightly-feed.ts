// Nightly installs find updates through electron-updater's GitHub provider, which reads
// releases.atom and takes the first tag on the nightly channel. That feed holds only the 10
// newest tags of any kind, so a burst of other tags hides the newest nightly and installs stop
// updating without an error. This fails when the feed's first nightly is not the newest one.
import { env, gh } from "../ci/github.ts";
import { latestNightly, NIGHTLY_TAG } from "./resolve.ts";

export type FeedState =
  | { kind: "ok" }
  | { kind: "unreadable" }
  | { kind: "hidden"; feedNightly: string | undefined; tags: string[] };

/** The release tags an Atom feed lists, in order, or undefined when `xml` is not an Atom feed. */
export function atomTags(xml: string) {
  // An error page can answer HTTP 200, so only an Atom document counts as read.
  if (!/<feed[\s>]/.test(xml)) return undefined;
  return Array.from(xml.matchAll(/href="[^"]*\/releases\/tag\/([^"]+)"/g), (match) =>
    decodeURIComponent(match[1]!),
  );
}

export function feedState(newest: string, xml: string | undefined): FeedState {
  const tags = xml === undefined ? undefined : atomTags(xml);
  if (!tags) return { kind: "unreadable" };
  const feedNightly = tags.find((tag) => NIGHTLY_TAG.test(tag));
  return feedNightly === newest ? { kind: "ok" } : { kind: "hidden", feedNightly, tags };
}

async function readFeed(url: string) {
  try {
    // Node waits minutes for a stalled response; this job has five.
    const response = await fetch(url, { signal: AbortSignal.timeout(30_000) });
    return response.ok ? await response.text() : undefined;
  } catch {
    return undefined;
  }
}

if (import.meta.main) {
  const newest = await latestNightly(gh);
  if (!newest) {
    console.log("No published nightly yet.");
    process.exit(0);
  }
  const url = `https://github.com/${env("GH_REPO")}/releases.atom`;
  let state = feedState(newest.tag_name, await readFeed(url));
  // The feed can lag a release published seconds ago, so read it again before calling it hidden.
  for (let retry = 0; retry < 3 && state.kind === "hidden"; retry++) {
    await Bun.sleep(30_000);
    state = feedState(newest.tag_name, await readFeed(url));
  }
  switch (state.kind) {
    case "ok":
      console.log(`releases.atom offers ${newest.tag_name} to nightly installs.`);
      break;
    // An unreadable feed says nothing about its tags, and the next tick reads it again.
    case "unreadable":
      console.log(`::warning::${url} could not be read, so this run did not check it.`);
      break;
    case "hidden":
      throw new Error(
        `Nightly installs cannot see ${newest.tag_name}: the first nightly in releases.atom is ${state.feedNightly ?? "missing"} (feed: ${state.tags.join(", ")}). Delete the tags that pushed it out; see docs/operations/development.md#updates-and-releases.`,
      );
    default: {
      const _exhaustive: never = state;
      throw new Error(`Unknown feed state ${JSON.stringify(_exhaustive)}`);
    }
  }
}
