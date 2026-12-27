import type { ContextMenuItem } from "inkling-library-core/desktop";

export type MenuAction = Extract<ContextMenuItem, { type: "item" }>;
export type MenuEntry =
  | ContextMenuItem
  | { type: "spaces"; items: MenuAction[] }
  | { type: "colors"; items: MenuAction[] };

const groups = [
  { type: "spaces", ids: /^(space:|allow:)/ },
  { type: "colors", ids: /^color:/ },
] as const;

/** Grouping is presentation only: action IDs still belong to their callers. */
export function presentMenu(items: ContextMenuItem[]): MenuEntry[] {
  const groupOf = (item: ContextMenuItem) =>
    item.type === "item" ? groups.find((group) => group.ids.test(item.id)) : undefined;
  const entries: MenuEntry[] = [];
  const placed = new Set<string>();
  for (const item of items) {
    const group = groupOf(item);
    if (group) {
      if (placed.has(group.type)) continue;
      placed.add(group.type);
      entries.push({
        type: group.type,
        items: items.filter((candidate): candidate is MenuAction => groupOf(candidate) === group),
      });
    } else if (
      item.type !== "separator" ||
      (entries.length && entries.at(-1)?.type !== "separator")
    ) {
      entries.push(item);
    }
  }
  if (entries.at(-1)?.type === "separator") entries.pop();
  return entries;
}
