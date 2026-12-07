import { expect, test } from "bun:test";
import { isReleaseNoteTitle } from "./pr-rules.ts";

test.each([
  ["fix(reader): code blocks keep line breaks", true],
  ["feat!: drop the old library format", true],
  ["chore(deps): batch Dependabot updates for 2026-12-05", true],
  ['Revert "feat(cards): draw notes as paper"', true],
  ["Fix the reader", false],
  ["root: bump electron", false],
  ["fix(reader):no space", false],
])("%s is a release-note title: %p", (title, expected) => {
  expect(isReleaseNoteTitle(title)).toBe(expected);
});
