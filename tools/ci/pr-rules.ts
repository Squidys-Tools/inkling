// Fails a PR whose title can't seed the release notes GitHub generates from PR titles.
import { env } from "./github.ts";

const CONVENTIONAL =
  /^(?:feat|fix|perf|refactor|docs|test|build|ci|chore|style|revert)(?:\([\w./-]+\))?!?: \S/;

export const isReleaseNoteTitle = (title: string) =>
  CONVENTIONAL.test(title) || title.startsWith('Revert "');

if (import.meta.main) {
  const title = env("PR_TITLE");
  if (!isReleaseNoteTitle(title)) {
    console.error(
      `Title "${title}" is not a conventional commit, such as "fix(reader): code blocks keep line breaks". Release notes are drafted from PR titles.`,
    );
    process.exit(1);
  }
}
