import { expect, test } from "bun:test";
import { previousReleaseTag } from "./notes.ts";

const published = (...tags: string[]) => tags.map((tag_name) => ({ tag_name, draft: false }));

const releases = [
  ...published(
    "v0.1.0",
    "v0.1.1",
    "v0.1.1-nightly.20261207.90",
    "v0.1.1-nightly.20261208.91",
    "v0.1.2-nightly.20261209.95",
    // Run numbers compare as numbers, not text: run 100 follows run 99.
    "v0.1.2-nightly.20261210.99",
    "v0.1.2-nightly.20261210.100",
    "v0.1.10",
    "v0.1.2-preview.20261209.4",
    "update-feed",
  ),
  { tag_name: "v0.1.2-nightly.20261210.101", draft: true },
];

test.each([
  [
    "a nightly starts at the previous nightly, not a newer stable",
    "v0.1.2-nightly.20261209.95",
    "v0.1.1-nightly.20261208.91",
  ],
  ["run numbers compare numerically", "v0.1.2-nightly.20261211.102", "v0.1.2-nightly.20261210.100"],
  ["a stable starts at the previous stable, not the nightly it promotes", "v0.1.2", "v0.1.1"],
  ["versions compare numerically", "v0.1.11", "v0.1.10"],
  ["the first of a channel has no start", "v0.0.9", undefined],
  ["drafts do not count", "v0.1.2-nightly.20261210.102", "v0.1.2-nightly.20261210.100"],
])("%s", (_name, tag, start) => {
  expect(previousReleaseTag(tag, releases)).toBe(start);
});

test("a tag outside the release scheme fails", () => {
  expect(() => previousReleaseTag("v0.2.0-preview.20261210.1", releases)).toThrow(/channel/);
});
