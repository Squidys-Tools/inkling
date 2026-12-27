import { execFile } from "node:child_process";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import type { Plugin } from "vite";

const id = "virtual:recent-history";
const git = promisify(execFile);
const cwd = fileURLToPath(new URL(".", import.meta.url));
export type Change = {
  id: string;
  date: string;
  kind: "New" | "Fixed" | "Faster";
  text: string;
  pr?: string;
};
const kinds = { feat: "New", fix: "Fixed", perf: "Faster" } as const;
const hiddenScopes = new Set(["site", "ci", "release", "repo", "tests", "verify"]);

export function parseHistory(log: string): Change[] {
  return log
    .trim()
    .split("\n")
    .flatMap((line) => {
      const [sha, date, title] = line.split("\t", 3);
      if (!sha || !/^\d{4}-\d{2}-\d{2}$/u.test(date ?? "") || !title) return [];
      const match = /^(feat|fix|perf)(?:\((\w+)[^)]*\))?!?: (.+?)(?: \(#(\d+)\))?$/u.exec(title);
      if (!match || hiddenScopes.has(match[2])) return [];
      const [, kind, , text, pr] = match;
      return [
        {
          id: sha,
          date,
          kind: kinds[kind as keyof typeof kinds],
          text: text.charAt(0).toUpperCase() + text.slice(1),
          pr,
        },
      ];
    });
}

type Commit = { sha: string; commit: { author: { date: string }; message: string } };

async function lookup() {
  try {
    const response = await fetch(
      "https://api.github.com/repos/Squidys-Tools/inkling/commits?sha=main&per_page=40",
      { signal: AbortSignal.timeout(5000), headers: { Accept: "application/vnd.github+json" } },
    );
    if (response.ok) {
      const commits = (await response.json()) as Commit[];
      const log = commits.map(
        ({ sha, commit }) =>
          `${sha}\t${commit.author.date.slice(0, 10)}\t${commit.message.split("\n", 1)[0]}`,
      );
      if (log.length) return parseHistory(log.join("\n"));
    }
  } catch {
    // A static deploy may be offline, and its checkout may be shallow.
  }
  try {
    const { stdout } = await git("git", ["log", "-40", "--format=%H%x09%as%x09%s"], {
      cwd,
      timeout: 3000,
    });
    return parseHistory(stdout);
  } catch {
    return [];
  }
}

export function recentHistory(): Plugin {
  let history: ReturnType<typeof lookup> | undefined;
  return {
    name: "inkling-recent-history",
    resolveId: { filter: { id: /^virtual:recent-history$/u }, handler: () => `\0${id}` },
    load: {
      filter: { id: /^\0virtual:recent-history$/u },
      async handler() {
        history ??= lookup();
        return `export default ${JSON.stringify(await history)};`;
      },
    },
  };
}
