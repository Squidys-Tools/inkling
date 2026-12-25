import { ITEM_KINDS } from "@inkling/contracts/item-kinds";
import type { AgentSession } from "./connect.ts";

// What the command line and the MCP server share: how words the user or a model typed become
// a request, and how an answer's times read.

export class BadInput extends Error {}

/** Refuses a detail that what is being saved has no place for, rather than dropping it. */
export function checkDetails(
  saving: "link" | "file" | "note" | "quote",
  { title, attribution, source }: { title?: string; attribution?: string; source?: string },
) {
  if (saving !== "quote" && (attribution !== undefined || source !== undefined))
    throw new BadInput("Only a quote takes who said it and where it is from.");
  if (title !== undefined && (saving === "quote" || saving === "file"))
    throw new BadInput(`A ${saving} takes no title.`);
}

const parseKind = (value: string) => {
  const kind = ITEM_KINDS.find((name) => name.toLowerCase() === value.trim().toLowerCase());
  if (kind) return kind;
  throw new BadInput(`There is no kind called "${value}". Use one of ${ITEM_KINDS.join(", ")}.`);
};

/** A day or a time as epoch milliseconds. A day is the user's own, and `end` takes all of it. */
function parseTime(value: string, end = false) {
  const day = /^(\d{4})-(\d{2})-(\d{2})$/u.exec(value.trim());
  const time = day
    ? new Date(
        Number(day[1]),
        Number(day[2]) - 1,
        Number(day[3]),
        ...(end ? ([23, 59, 59, 999] as const) : ([0, 0, 0, 0] as const)),
      ).getTime()
    : Date.parse(value);
  if (Number.isNaN(time)) throw new BadInput(`"${value}" is not a date. Write it like 2026-03-31.`);
  return time;
}

export type Filters = { kind?: string; space?: string; since?: string; until?: string };

/** The filters a request takes, from a kind, a Space's name or id, and two dates. */
export async function toFilters(session: AgentSession, { kind, space, since, until }: Filters) {
  let spaceId: string | undefined;
  if (space) {
    const spaces = await session.call("agentSpaces", {});
    const name = space.trim().toLowerCase();
    const found =
      spaces.find(({ id }) => id === space) ??
      spaces.find((candidate) => candidate.name.toLowerCase() === name);
    if (!found) throw new BadInput(`There is no Space called "${space}".`);
    spaceId = found.id;
  }
  return {
    kind: kind ? parseKind(kind) : undefined,
    spaceId,
    since: since ? parseTime(since) : undefined,
    until: until ? parseTime(until, true) : undefined,
  };
}

export const dated = <T extends { savedAt: number }>({ savedAt, ...item }: T) => ({
  ...item,
  savedAt: new Date(savedAt).toISOString(),
});
