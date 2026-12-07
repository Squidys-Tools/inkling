import { expect, test } from "bun:test";
import { hasProblemAndFix, isReleaseNoteTitle } from "./pr-rules.ts";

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

test.each([
  ["## Problem\nIt broke.\n\n## Fix\nIt works.", "squidllee", true],
  ["## Problem\nIt broke.", "squidllee", false],
  ["Problem: it broke. Fix: it works.", "squidllee", false],
  ["Bumps electron from 39 to 40.", "dependabot[bot]", true],
])("body %#: has problem and fix: %p", (body, author, expected) => {
  expect(hasProblemAndFix(body, author)).toBe(expected);
});
