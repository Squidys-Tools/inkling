import { type Command, shortcuts } from "@inkling/contracts/shortcuts";
import { createAtom } from "@tanstack/react-store";
import { railSections } from "../settings/sections.ts";

/** One row of the search field's command list; `action` runs through the same dispatch as a program's. */
export type CommandRow = {
  id: string;
  label: string;
  action: { command: Command } | { command: "navigate"; to: string };
  /** Destinations clear the search, as the sidebar's own links do. */
  clearsSearch?: boolean;
};

export type CommandContext = {
  /** Commands a mounted component answers itself (the file picker, the sidebar, the shortcuts dialog). */
  handled: ReadonlySet<Command>;
  canGoBack: boolean;
  canGoForward: boolean;
  /** The current path, which a Settings row keeps under the sheet. */
  path: string;
  spaces: readonly { id: string; name: string }[];
};

/** When a command makes sense; a command missing here always does. */
const offered: Partial<Record<Command, (context: CommandContext) => boolean>> = {
  // The field is already focused.
  search: () => false,
  addFile: (context) => context.handled.has("addFile"),
  toggleSidebar: (context) => context.handled.has("toggleSidebar"),
  showShortcuts: (context) => context.handled.has("showShortcuts"),
  back: (context) => context.canGoBack,
  forward: (context) => context.canGoForward,
};

/** Every row the context offers, in the order an empty filter lists them. */
export function commandRows(context: CommandContext): CommandRow[] {
  const commands = (Object.keys(shortcuts) as Command[])
    .filter((command) => offered[command]?.(context) ?? true)
    .map((command) => ({ id: command, label: shortcuts[command].label, action: { command } }));
  const go = (id: string, name: string, to: string): CommandRow => ({
    id,
    label: `Go to ${name}`,
    action: { command: "navigate", to },
    clearsSearch: true,
  });
  const destinations = [
    go("go:everything", "Everything", "/"),
    ...context.spaces.map((space) =>
      go(`space:${space.id}`, `Space: ${space.name}`, `/space/${encodeURIComponent(space.id)}`),
    ),
    go("go:archive", "Archive", "/archive"),
  ];
  // General is what the Settings command opens.
  const settings = railSections
    .filter((section) => section.id !== "general")
    .map((section): CommandRow => ({
      id: `settings:${section.id}`,
      label: `Open Settings: ${section.label}`,
      action: { command: "navigate", to: `${context.path}?settings=${section.id}` },
    }));
  return [...commands, ...destinations, ...settings];
}

const wordStart = (text: string, at: number) => at === 0 || /[\s:/-]/u.test(text[at - 1]!);

/**
 * How well `filter` matches `label`, or null when it does not. A run of the
 * filter inside the label beats letters scattered through it, and a run at
 * the start of the label or of a word beats one inside a word.
 */
function fuzzyScore(label: string, filter: string) {
  const text = label.toLowerCase();
  const query = filter.trim().toLowerCase().replace(/\s+/gu, " ");
  if (!query) return 0;
  const at = text.indexOf(query);
  if (at >= 0) return (at === 0 ? 3000 : wordStart(text, at) ? 2000 : 1000) - at;
  let score = 0;
  let from = 0;
  let previous = -2;
  for (const char of query.replaceAll(" ", "")) {
    const found = text.indexOf(char, from);
    if (found < 0) return null;
    score += found === previous + 1 ? 3 : wordStart(text, found) ? 2 : 0;
    previous = found;
    from = found + 1;
  }
  return score - text.length / 100;
}

/** The rows that match, best first; equal matches keep the listed order. */
export function rankRows(rows: readonly CommandRow[], filter: string) {
  return rows
    .map((row, index) => ({ row, index, score: fuzzyScore(row.label, filter) }))
    .filter((entry): entry is typeof entry & { score: number } => entry.score !== null)
    .sort((a, b) => b.score - a.score || a.index - b.index)
    .map((entry) => entry.row);
}

/** The field in command mode: what follows the `>`, and the highlighted row. */
export type CommandMode = { filter: string; active: number } | null;

/**
 * What the field shows. Command mode never writes the search query, so the
 * query typed before the `>` is still there when the mode ends.
 */
export const fieldValue = (mode: CommandMode, query: string) => (mode ? `>${mode.filter}` : query);

/** The field changed: the next mode, and the search query to set, or null to leave search alone. */
export function fieldInput(mode: CommandMode, value: string) {
  if (value.startsWith(">")) return { mode: { filter: value.slice(1), active: 0 }, query: null };
  // Deleting the `>` ends the mode and brings the earlier query back.
  if (mode) return { mode: null, query: null };
  return { mode: null, query: value };
}

/** ↑ and ↓ wrap around the list. */
export const moveActive = (mode: NonNullable<CommandMode>, step: number, count: number) =>
  count === 0 ? mode : { ...mode, active: (mode.active + step + count) % count };

/** The open command list, for the window state API and the `choose` command. */
export const commandList = createAtom<{
  rows: readonly CommandRow[];
  choose: (id: string) => void;
} | null>(null);
