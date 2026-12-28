import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import type { Plugin } from "vite";

const id = "virtual:recent-history";
const changelogPath = fileURLToPath(new URL("../../CHANGELOG.md", import.meta.url));

export type ReleaseChangeKind = "New" | "Fixed" | "Faster";

export interface ReleaseNoteItem {
  kind: ReleaseChangeKind;
  text: string;
}

export interface ChangelogRelease {
  version: string;
  items: ReleaseNoteItem[];
}

const HEADING_RE = /^##\s+v?(\d+\.\d+\.\d+)\s*$/u;
const ITEM_RE = /^-\s+(?:\*\*(New|Fixed|Faster)\*\*:\s*)?(.+)$/u;

/** Parses stable release sections (`## X.Y.Z`) from `CHANGELOG.md`, ignoring prerelease headings. */
export function parseChangelog(markdown: string): ChangelogRelease[] {
  const releases: ChangelogRelease[] = [];
  let current: ChangelogRelease | null = null;

  for (const rawLine of markdown.split(/\r?\n/u)) {
    const line = rawLine.trim();
    if (!line) continue;

    if (line.startsWith("## ")) {
      const match = HEADING_RE.exec(line);
      if (match) {
        current = { version: match[1]!, items: [] };
        releases.push(current);
      } else {
        // Skip non-stable headings (e.g. Unreleased or prerelease tags).
        current = null;
      }
      continue;
    }

    if (!current) continue;
    const itemMatch = ITEM_RE.exec(line);
    if (!itemMatch) continue;
    const kind = (itemMatch[1] as ReleaseChangeKind | undefined) ?? "New";
    const text = itemMatch[2]!.trim();
    if (!text) continue;
    current.items.push({ kind, text });
  }

  return releases.filter((release) => release.items.length > 0);
}

/** `virtual:recent-history`: stable per-version release notes parsed from root `CHANGELOG.md` at build time. */
export function recentHistory(): Plugin {
  let releases: Promise<ChangelogRelease[]> | undefined;
  return {
    name: "inkling-recent-history",
    resolveId: {
      filter: { id: /^virtual:recent-history$/u },
      handler: () => `\0${id}`,
    },
    load: {
      filter: { id: /^\0virtual:recent-history$/u },
      async handler() {
        releases ??= readFile(changelogPath, "utf8")
          .then(parseChangelog)
          .catch(() => []);
        return `export default ${JSON.stringify(await releases)};`;
      },
    },
  };
}
