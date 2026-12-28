import { expect, test } from "bun:test";
import { parseGitHubCommits, parseHistory } from "./recentHistory.ts";

test("recovers public-facing changes and stable PR links from the build history", () => {
  const changes = parseHistory(
    [
      "one\t2026-12-10\tfeat(library)!: keep titles (#654)",
      "two\t2026-12-10\tfix(site): internal polish (#653)",
      "three\t2026-12-09\tperf: cache search",
      "four\t2026-12-08\tdocs(verify): internal setup",
      "not history",
    ].join("\n"),
  );
  expect(changes).toEqual([
    { id: "one", date: "2026-12-10", kind: "New", text: "Keep titles", pr: "654" },
    { id: "three", date: "2026-12-09", kind: "Faster", text: "Cache search", pr: undefined },
  ]);
  expect(parseHistory("")).toEqual([]);
});

test("handles empty, whitespace, CRLF, and malformed GitHub release histories gracefully", () => {
  expect(parseHistory("   \r\n\t  \n")).toEqual([]);
  expect(
    parseHistory("a1\t2026-12-11\tfix(search): trim punctuation\r\nb2\t2026-12-10\tchore: bump"),
  ).toEqual([{ id: "a1", date: "2026-12-11", kind: "Fixed", text: "Trim punctuation", pr: undefined }]);

  expect(parseGitHubCommits([])).toEqual([]);
  expect(parseGitHubCommits(null)).toEqual([]);
  expect(parseGitHubCommits({ message: "API rate limit exceeded" })).toEqual([]);
  expect(
    parseGitHubCommits([
      null,
      { sha: "bad" },
      { sha: "ok1", commit: { author: { date: "2026-12-12T08:00:00Z" }, message: "feat(reader): keep scroll\n\nbody" } },
      { sha: "hidden", commit: { author: { date: "2026-12-12T07:00:00Z" }, message: "fix(ci): cache key" } },
    ]),
  ).toEqual([{ id: "ok1", date: "2026-12-12", kind: "New", text: "Keep scroll", pr: undefined }]);
});
