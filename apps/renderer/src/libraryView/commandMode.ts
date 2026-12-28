import { type Command, shortcuts } from "inkling-library-core/shortcuts";
import type { SpaceKind } from "inkling-library-core";
import { createAtom } from "@tanstack/react-store";
import { kindName } from "../library/spaceNames.ts";
import { railSections } from "../settings/sections.ts";

type CommandGroup = "Commands" | "Go to" | "Settings";

/** One row of the search field's command list; `action` runs through the same dispatch as a program's. */
export type CommandRow = {
  id: string;
  group: CommandGroup;
  /** What the row shows: a destination's own name, without its group. */
  label: string;
  /** The full name, such as "Go to Pile: Recipes", which the filter also matches and programs read. */
  phrase: string;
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
  spaces: readonly { id: string; name: string; kind: SpaceKind }[];
};

const always = () => true;

// Every command states when the list offers it, so a new one fails tsc until it does. The field
// has focus while the list is open and the item view makes it inert, so a command that acts on
// an open item or a focused card is never offered here.
const offered: Record<Command, (context: CommandContext) => boolean> = {
  // The field is already focused.
  search: () => false,
  addNote: always,
  addQuote: always,
  addFile: (context) => context.handled.has("addFile"),
  toggleSidebar: (context) => context.handled.has("toggleSidebar"),
  showShortcuts: (context) => context.handled.has("showShortcuts"),
  openSettings: always,
  back: (context) => context.canGoBack,
  forward: (context) => context.canGoForward,
  // The grid sizes its cards, so these do something only while it shows.
  largerCards: (context) => context.handled.has("largerCards"),
  smallerCards: (context) => context.handled.has("smallerCards"),
  resetCardSize: (context) => context.handled.has("resetCardSize"),
  // The grid answers these for its focused card or its selection, which the list's focus leaves behind.
  previousItem: () => false,
  nextItem: () => false,
  quickPreview: () => false,
  selectAll: () => false,
  clearSelection: () => false,
  moveToTrash: () => false,
  shuffle: always,
};

/** Every row the context offers, in the order an empty filter lists them. */
export function commandRows(context: CommandContext): CommandRow[] {
  const commands = (Object.keys(shortcuts) as Command[])
    .filter((command) => offered[command](context))
    .map((command): CommandRow => ({
      id: command,
      group: "Commands",
      label: shortcuts[command].label,
      phrase: shortcuts[command].label,
      action: { command },
    }));
  const go = (id: string, label: string, phrase: string, to: string): CommandRow => ({
    id,
    group: "Go to",
    label,
    phrase: `Go to ${phrase}`,
    action: { command: "navigate", to },
    clearsSearch: true,
  });
  const destinations = [
    go("go:everything", "Everything", "Everything", "/"),
    ...context.spaces.map((space) =>
      go(
        `space:${space.id}`,
        space.name,
        `${kindName(space.kind)}: ${space.name}`,
        `/space/${encodeURIComponent(space.id)}`,
      ),
    ),
    go("go:trash", "Trash", "Trash", "/trash"),
  ];
  // General is what the Settings command opens.
  const settings = railSections
    .filter((section) => section.id !== "general")
    .map((section): CommandRow => ({
      id: `settings:${section.id}`,
      group: "Settings",
      label: section.label,
      phrase: `Open Settings: ${section.label}`,
      action: { command: "navigate", to: `${context.path}?settings=${section.id}` },
    }));
  return [...commands, ...destinations, ...settings];
}

const wordStart = (text: string, at: number) => at === 0 || /[\s:/-]/u.test(text[at - 1]!);

// A match at or above this is a run of the filter's letters, not letters scattered through a name.
const close = 1000;

/**
 * How well `filter` matches `name`, or null when it does not. The filter at the start of the
 * name beats it at the start of a word, which beats it inside a word, which beats each of its
 * words starting a word of the name; all of these beat its letters scattered through the name.
 */
function fuzzyScore(name: string, query: string) {
  const text = name.toLowerCase();
  const at = text.indexOf(query);
  if (at >= 0)
    return (at === 0 ? 4 : wordStart(text, at) ? 3 : 2) * close + 999 - Math.min(at, 999);
  let from = 0;
  const wordStarts = query.split(" ").every((word) => {
    let found = text.indexOf(word, from);
    while (found >= 0 && !wordStart(text, found)) found = text.indexOf(word, found + 1);
    from = found + word.length;
    return found >= 0;
  });
  if (wordStarts) return close + 999 - Math.min(text.length, 999);
  let score = 0;
  let previous = -2;
  from = 0;
  for (const char of query.replaceAll(" ", "")) {
    const found = text.indexOf(char, from);
    if (found < 0) return null;
    score += found === previous + 1 ? 3 : wordStart(text, found) ? 2 : 0;
    previous = found;
    from = found + 1;
  }
  return Math.min(score, close - 1);
}

/**
 * The rows that match, best first, gathered under their groups in the order each group's best
 * row ranks. Once any row matches closely, rows that only match by scattered letters drop out.
 */
export function rankRows(rows: readonly CommandRow[], filter: string) {
  const query = filter.trim().toLowerCase().replace(/\s+/gu, " ");
  if (!query) return [...rows];
  const scored = rows.flatMap((row, index) => {
    const scores = [fuzzyScore(row.label, query), fuzzyScore(row.phrase, query)];
    const best = Math.max(...scores.map((score) => score ?? -1));
    return best < 0 ? [] : [{ row, index, score: best }];
  });
  const floor = scored.some((entry) => entry.score >= close) ? close : 0;
  const ranked = scored
    .filter((entry) => entry.score >= floor)
    .sort((a, b) => b.score - a.score || a.index - b.index)
    .map((entry) => entry.row);
  const groups = [...new Set(ranked.map((row) => row.group))];
  return groups.flatMap((group) => ranked.filter((row) => row.group === group));
}

/** The field in command mode: what follows the `>`, which the field shows as a mark, and the highlighted row. */
export type CommandMode = { filter: string; active: number } | null;

/**
 * What the field shows. Command mode never writes the search query, so the
 * query typed before the `>` is still there when the mode ends.
 */
export const fieldValue = (mode: CommandMode, query: string) => (mode ? mode.filter : query);

/** The field changed: the next mode, and the search query to set, or null to leave search alone. */
export function fieldInput(mode: CommandMode, value: string) {
  if (mode) return { mode: { filter: value, active: 0 }, query: null };
  if (value.startsWith(">")) return { mode: { filter: value.slice(1), active: 0 }, query: null };
  return { mode: null, query: value };
}

/**
 * Escape, or Backspace before the first letter (deleting the `>`), leaves command mode. With a
 * query typed before the `>`, the field goes back to it; with none, it closes.
 */
export const leaving = (query: string) => (query === "" ? "close" : "search");

/** ↑ and ↓ wrap around the list. */
export const moveActive = (mode: NonNullable<CommandMode>, step: number, count: number) =>
  count === 0 ? mode : { ...mode, active: (mode.active + step + count) % count };

/** The open command list, for the window state API and the `choose` command. */
export const commandList = createAtom<{
  rows: readonly CommandRow[];
  choose: (id: string) => void;
} | null>(null);
