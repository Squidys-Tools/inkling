import { expect, test } from "bun:test";
import { shellWord } from "./shell-word.ts";

test("a name in a command to paste keeps its quotes and signs", () => {
  expect(shellWord("My Birds", "linux")).toBe("'My Birds'");
  expect(shellWord("$HOME's `id`", "linux")).toBe("'$HOME'\\''s `id`'");
  expect(shellWord("My Birds", "win32")).toBe('"My Birds"');
  expect(shellWord('Saved "drafts"', "win32")).toBe(`'Saved "drafts"'`);
  expect(shellWord("Bob's $5", "win32")).toBe("'Bob''s $5'");
});
