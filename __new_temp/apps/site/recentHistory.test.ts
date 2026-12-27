import { expect, test } from "bun:test";
import { parseHistory } from "./recentHistory.ts";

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
