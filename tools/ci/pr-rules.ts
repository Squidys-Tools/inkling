// Fails a PR whose title can't seed release notes, or that writes the changelog outside a release.
import { env, gh, type GitHub } from "./github.ts";

const CONVENTIONAL =
  /^(?:feat|fix|perf|refactor|docs|test|build|ci|chore|style|revert)(?:\([\w./-]+\))?!?: \S/;
const RELEASE = /^docs\(changelog\)/;

export function prRuleViolations(title: string, files: string[]) {
  const violations: string[] = [];
  if (!CONVENTIONAL.test(title) && !title.startsWith('Revert "')) {
    violations.push(
      `Title "${title}" is not a conventional commit, such as "fix(reader): code blocks keep line breaks". Release notes are drafted from PR titles.`,
    );
  }
  if (files.includes("docs/changelog.md") && !RELEASE.test(title)) {
    violations.push(
      "Only a docs(changelog) release PR edits docs/changelog.md. The changelog is written when a release is cut; see the rules at its top.",
    );
  }
  return violations;
}

export async function checkPr(api: GitHub, pr: number) {
  const { title } = await api.get<{ title: string }>(`repos/{owner}/{repo}/pulls/${pr}`);
  const files = await api.list<{ filename: string }>(
    `repos/{owner}/{repo}/pulls/${pr}/files?per_page=100`,
  );
  return prRuleViolations(
    title,
    files.map((file) => file.filename),
  );
}

if (import.meta.main) {
  const violations = await checkPr(gh, Number(env("PR_NUMBER")));
  for (const violation of violations) console.error(violation);
  if (violations.length > 0) process.exit(1);
}
