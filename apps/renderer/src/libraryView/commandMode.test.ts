import { expect, test } from "bun:test";
import {
  type CommandContext,
  type CommandMode,
  commandRows,
  fieldInput,
  fieldValue,
  leaving,
  moveActive,
  rankRows,
} from "./commandMode.ts";

const context: CommandContext = {
  handled: new Set(["addFile", "toggleSidebar", "showShortcuts", "search"]),
  canGoBack: false,
  canGoForward: false,
  path: "/space/s1",
  spaces: [
    { id: "s1", name: "Design references", kind: "regular" },
    { id: "s2", name: "Recipes", kind: "smart" },
  ],
};
const ids = (rows: { id: string }[]) => rows.map((row) => row.id);

test("only commands that do something here are offered", () => {
  const offered = ids(commandRows(context));
  // The field is already focused, and there is no history to step through.
  expect(offered).not.toContain("search");
  expect(offered).not.toContain("back");
  expect(offered).not.toContain("forward");
  expect(offered).toContain("addNote");
  // The grid's own keys act on a focused card or the selection, never from the field.
  const gridOnly = ["previousItem", "nextItem", "quickPreview", "selectAll", "clearSelection"];
  for (const command of gridOnly) expect(offered).not.toContain(command);

  const later = ids(commandRows({ ...context, canGoBack: true, canGoForward: true }));
  expect(later).toContain("back");
  expect(later).toContain("forward");

  // Nothing mounted answers these, so running them would do nothing.
  const bare = ids(commandRows({ ...context, handled: new Set() }));
  expect(bare).not.toContain("addFile");
  expect(bare).not.toContain("toggleSidebar");
  expect(bare).not.toContain("showShortcuts");
});

test("destinations and settings sections run as navigations", () => {
  const rows = commandRows(context);
  const space = rows.find((row) => row.id === "space:s1");
  expect(space).toMatchObject({
    group: "Go to",
    label: "Design references",
    phrase: "Go to Pile: Design references",
    action: { command: "navigate", to: "/space/s1" },
    clearsSearch: true,
  });
  // The sheet opens over the page the person is on.
  expect(rows.find((row) => row.id === "settings:library")?.action).toEqual({
    command: "navigate",
    to: "/space/s1?settings=library",
  });
  // General is the Settings command itself.
  expect(ids(rows)).not.toContain("settings:general");
});

test("a run of letters at a word start ranks above scattered letters", () => {
  const rows = commandRows(context);
  expect(ids(rankRows(rows, "rec"))[0]).toBe("space:s2");
  expect(ids(rankRows(rows, "tras"))[0]).toBe("go:trash");
  // The full phrase matches, though the row shows only the name.
  expect(ids(rankRows(rows, "go to trail recipes"))).toEqual(["space:s2"]);
  expect(ids(rankRows(rows, "open settings storage"))).toEqual(["settings:library"]);
  // With no close match, letters in order across words still find a row.
  expect(ids(rankRows(rows, "go dsg"))).toEqual(["space:s1"]);
  expect(rankRows(rows, "zzz")).toEqual([]);
});

test("scattered letters drop out once any row matches closely", () => {
  const rows = commandRows(context);
  // Only the Pile's own phrase holds "pile" as one run of letters, so scattered matches drop out.
  expect(ids(rankRows(rows, "pile"))).toEqual(["space:s1"]);
  expect(ids(rankRows(rows, "app"))).toEqual(["settings:appearance"]);
});

test("rows stay under their group, groups ordered by their best match", () => {
  const ranked = rankRows(commandRows(context), "n");
  const groups = ranked.map((row) => row.group);
  // "New note" leads, so Commands comes first; each group's rows stay together.
  expect(ranked[0]!.id).toBe("addNote");
  expect(groups).toEqual([...groups].sort((a, b) => groups.indexOf(a) - groups.indexOf(b)));
});

test("an empty filter keeps the listed order", () => {
  const rows = commandRows(context);
  expect(rankRows(rows, "  ")).toEqual(rows);
});

test("leaving command mode brings back the query typed before the `>`", () => {
  const query = "blue chairs";
  let mode = null as CommandMode;
  const type = (value: string) => {
    const next = fieldInput(mode, value);
    mode = next.mode;
    // Command mode never runs or rewrites the search.
    expect(next.query).toBeNull();
  };

  type(">");
  // The field shows the `>` as a mark, so what is typed after it is the whole value.
  expect(fieldValue(mode, query)).toBe("");
  type("tra");
  expect(mode).toEqual({ filter: "tra", active: 0 });
  // Emptying the filter keeps command mode; Backspace before it or Escape ends it.
  type("");
  expect(mode).not.toBeNull();
  expect(leaving(query)).toBe("search");
  mode = null;
  expect(fieldValue(mode, query)).toBe(query);
  // With no earlier query, Escape closes the field instead.
  expect(leaving("")).toBe("close");
});

test("typing outside command mode searches", () => {
  expect(fieldInput(null, "chairs")).toEqual({ mode: null, query: "chairs" });
});

test("arrow keys wrap around the list", () => {
  const mode = { filter: "", active: 0 };
  expect(moveActive(mode, -1, 3).active).toBe(2);
  expect(moveActive({ ...mode, active: 2 }, 1, 3).active).toBe(0);
  expect(moveActive(mode, 1, 0)).toBe(mode);
});
