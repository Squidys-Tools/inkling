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
  const trimmed = log.trim();
  if (!trimmed) return [];
  return trimmed
    .split(/\r?\n/u)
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

type Commit = { sha?: unknown; commit?: { author?: { date?: unknown }; message?: unknown } };

/** Converts a GitHub commits API JSON payload into public changes, returning [] on empty or malformed data. */
export function parseGitHubCommits(payload: unknown): Change[] {
  if (!Array.isArray(payload) || payload.length === 0) return [];
  const lines: string[] = [];
  for (const item of payload as Commit[]) {
    if (!item || typeof item !== "object") continue;
    const sha = typeof item.sha === "string" ? item.sha.trim() : "";
    const date = typeof item.commit?.author?.date === "string" ? item.commit.author.date.slice(0, 10) : "";
    const message = typeof item.commit?.message === "string" ? item.commit.message.split(/\r?\n/u, 1)[0] : "";
    if (sha && date && message) lines.push(`${sha}\t${date}\t${message}`);
  }
  return lines.length > 0 ? parseHistory(lines.join("\n")) : [];
}

async function lookup() {
  try {
    const response = await fetch(
      "https://api.github.com/repos/getinkling/inkling/commits?sha=main&per_page=40",
      { signal: AbortSignal.timeout(5000), headers: { Accept: "application/vnd.github+json" } },
    );
    if (response.ok) {
      const payload: unknown = await response.json();
      const changes = parseGitHubCommits(payload);
      if (changes.length > 0) return changes;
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
