import { expect, test } from "bun:test";
import { prRuleViolations } from "./pr-rules.ts";

test.each([
  ["fix(reader): code blocks keep line breaks", [], 0],
  ["feat!: drop the old library format", [], 0],
  ["chore(deps): batch Dependabot updates for 2026-12-05", [], 0],
  ['Revert "feat(cards): draw notes as paper"', [], 0],
  ["docs(changelog): 0.1.0-alpha.1", ["docs/changelog.md"], 0],
  ["Fix the reader", [], 1],
  ["root: bump electron", [], 1],
  ["fix(reader):no space", [], 1],
  ["fix(reader): keep line breaks", ["apps/renderer/src/a.ts", "docs/changelog.md"], 1],
  ["Update stuff", ["docs/changelog.md"], 2],
] as const)("%s with %p has %i violations", (title, files, count) => {
  expect(prRuleViolations(title, [...files])).toHaveLength(count);
});
