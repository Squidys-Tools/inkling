import { expect, test } from "bun:test";
import { inOrder, noSelection, pruned, ranged, type Selection, toggled } from "./selection.ts";

const order = ["a", "b", "c", "d", "e"];
const picked = (state: Selection) => inOrder(state, order);

test("Ctrl-click toggles one card and moves the anchor to it", () => {
  const one = toggled(noSelection, "b");
  expect(picked(one)).toEqual(["b"]);
  const two = toggled(one, "d");
  expect(picked(two)).toEqual(["b", "d"]);
  expect(two.anchor).toBe("d");
  const back = toggled(two, "b");
  expect(picked(back)).toEqual(["d"]);
  expect(back.anchor).toBe("b");
});

test("Shift-click selects from the anchor in grid order, either way, and replaces the rest", () => {
  const start = toggled(toggled(noSelection, "a"), "c");
  expect(picked(ranged(start, order, "e"))).toEqual(["c", "d", "e"]);
  expect(picked(ranged(start, order, "a"))).toEqual(["a", "b", "c"]);
  // Ctrl+Shift adds the range to what was picked.
  const kept = ranged(toggled(noSelection, "a"), order, "e", { from: null, keep: true });
  expect(picked(kept)).toEqual(order);
});

test("a Shift range keeps its anchor, so the next move grows or shrinks the same range", () => {
  // Shift+arrow from the focused card, with nothing picked yet.
  const first = ranged(noSelection, order, "c", { from: "b" });
  expect(picked(first)).toEqual(["b", "c"]);
  const grown = ranged(first, order, "e", { from: "c" });
  expect(picked(grown)).toEqual(["b", "c", "d", "e"]);
  const shrunk = ranged(grown, order, "a", { from: "e" });
  expect(picked(shrunk)).toEqual(["a", "b"]);
  expect(shrunk.anchor).toBe("b");
});

test("a range with no anchor in view starts at the card it reaches", () => {
  const gone: Selection = { ids: new Set(["z"]), anchor: "z" };
  expect(picked(ranged(gone, order, "c"))).toEqual(["c"]);
  expect(ranged(gone, order, "missing")).toBe(gone);
});

test("cards that leave the view leave the selection, and an unchanged one is kept as is", () => {
  const state = toggled(toggled(noSelection, "b"), "d");
  expect(pruned(state, order)).toBe(state);
  const after = pruned(state, ["a", "b", "c"]);
  expect([...after.ids]).toEqual(["b"]);
  expect(after.anchor).toBeNull();
  expect(pruned(noSelection, [])).toBe(noSelection);
});
