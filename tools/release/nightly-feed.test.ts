import { expect, test } from "bun:test";
import { feedState, type FeedState } from "./nightly-feed.ts";

const atom = (...tags: string[]) =>
  `<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xml:lang="en-US">
  <link type="text/html" rel="alternate" href="https://github.com/Squidys-Tools/inkling/releases"/>
${tags
  .map(
    (tag) =>
      `  <entry><link rel="alternate" type="text/html" href="https://github.com/Squidys-Tools/inkling/releases/tag/${encodeURIComponent(tag)}"/><title>inkling ${tag}</title></entry>`,
  )
  .join("\n")}
</feed>`;

const NEWEST = "v0.1.1-nightly.20261208.92";

const cases: [string, string | undefined, FeedState["kind"]][] = [
  ["the newest nightly leads the feed", atom(NEWEST, "v0.1.1-nightly.20261208.91"), "ok"],
  ["a stable ahead of the newest nightly does not hide it", atom("v0.1.1", NEWEST), "ok"],
  [
    "an older nightly is the feed's first nightly",
    atom("v0.1.1", "v0.1.1-nightly.20261208.91", NEWEST),
    "hidden",
  ],
  [
    "other tags pushed every nightly out",
    atom(...Array.from({ length: 10 }, (_, i) => `v0.0.${i}`)),
    "hidden",
  ],
  ["a missing response", undefined, "unreadable"],
  ["an HTML error page", "<html><body>Unicorn!</body></html>", "unreadable"],
];

test.each(cases)("%s", (_name, xml, kind) => {
  expect(feedState(NEWEST, xml).kind).toBe(kind);
});
