// Fails a PR whose title can't seed the release notes GitHub generates from PR titles,
// or whose body skips the problem and the fix.
import { env } from "./github.ts";

const CONVENTIONAL =
  /^(?:feat|fix|perf|refactor|docs|test|build|ci|chore|style|revert)(?:\([\w./-]+\))?!?: \S/;

export const isReleaseNoteTitle = (title: string) =>
  CONVENTIONAL.test(title) || title.startsWith('Revert "');

const BOT_AUTHORS = new Set(["dependabot[bot]"]);

export const hasProblemAndFix = (body: string, author: string) =>
  BOT_AUTHORS.has(author) || (/^## Problem\b/m.test(body) && /^## Fix\b/m.test(body));

if (import.meta.main) {
  const title = env("PR_TITLE");
  let failed = false;
  if (!isReleaseNoteTitle(title)) {
    console.error(
      `Title "${title}" is not a conventional commit, such as "fix(reader): code blocks keep line breaks". Release notes are drafted from PR titles.`,
    );
    failed = true;
  }
  if (!hasProblemAndFix(process.env.PR_BODY ?? "", process.env.PR_AUTHOR ?? "")) {
    console.error(
      "The body needs a `## Problem` and a `## Fix` section. Also name the model and harness that did the work, add `Closes #N` when an issue tracks it, and for a UI change add before and after images (a short video for motion) uploaded to GitHub, not committed.",
    );
    failed = true;
  }
  if (failed) process.exit(1);
}
