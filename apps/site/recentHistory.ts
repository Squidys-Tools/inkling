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
const LINE_SPLIT_RE = /\r?\n/u;
const ISO_DATE_RE = /^\d{4}-\d{2}-\d{2}$/u;
const COMMIT_TITLE_RE = /^(feat|fix|perf)(?:\((\w+)[^)]*\))?!?: (.+?)(?: \(#(\d+)\))?$/u;

function parseCommitEntry(sha: string, date: string, title: string): Change | null {
  if (!sha || !title || !ISO_DATE_RE.test(date)) return null;
  const match = COMMIT_TITLE_RE.exec(title);
  if (!match || (match[2] !== undefined && hiddenScopes.has(match[2]))) return null;
  const kind = match[1] as keyof typeof kinds;
  const text = match[3]!;
  return {
    id: sha,
    date,
    kind: kinds[kind],
    text: text.charAt(0).toUpperCase() + text.slice(1),
    pr: match[4],
  };
}

function firstLineOf(message: string): string {
  const nl = message.indexOf("\n");
  if (nl === -1) {
    return message.endsWith("\r") ? message.slice(0, -1) : message;
  }
  return nl > 0 && message.charCodeAt(nl - 1) === 13 ? message.slice(0, nl - 1) : message.slice(0, nl);
}

export function parseHistory(log: string): Change[] {
  const trimmed = log.trim();
  if (!trimmed) return [];
  const lines = trimmed.split(LINE_SPLIT_RE);
  const out: Change[] = [];
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]!;
    const firstTab = line.indexOf("\t");
    if (firstTab <= 0) continue;
    const secondTab = line.indexOf("\t", firstTab + 1);
    if (secondTab <= firstTab + 1) continue;
    const entry = parseCommitEntry(
      line.slice(0, firstTab),
      line.slice(firstTab + 1, secondTab),
      line.slice(secondTab + 1),
    );
    if (entry) out.push(entry);
  }
  return out;
}

type Commit = { sha?: unknown; commit?: { author?: { date?: unknown }; message?: unknown } };

/** Converts a GitHub commits API JSON payload into public changes, returning [] on empty or malformed data. */
export function parseGitHubCommits(payload: unknown): Change[] {
  if (!Array.isArray(payload) || payload.length === 0) return [];
  const out: Change[] = [];
  for (let i = 0; i < payload.length; i++) {
    const item = payload[i] as Commit;
    if (!item || typeof item !== "object") continue;
    const sha = typeof item.sha === "string" ? item.sha.trim() : "";
    const rawDate = item.commit?.author?.date;
    const date = typeof rawDate === "string" ? rawDate.slice(0, 10) : "";
    const rawMessage = item.commit?.message;
    const title = typeof rawMessage === "string" ? firstLineOf(rawMessage) : "";
    const entry = parseCommitEntry(sha, date, title);
    if (entry) out.push(entry);
  }
  return out;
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
  let moduleCode: Promise<string> | undefined;
  return {
    name: "inkling-recent-history",
    resolveId: { filter: { id: /^virtual:recent-history$/u }, handler: () => `\0${id}` },
    load: {
      filter: { id: /^\0virtual:recent-history$/u },
      handler() {
        moduleCode ??= lookup().then((changes) => `export default ${JSON.stringify(changes)};`);
        return moduleCode;
      },
    },
  };
}
