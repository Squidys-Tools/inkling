import { expect, test } from "bun:test";
import type { Space } from "inkling-library-core";
import { editedSpaceQuery } from "./spaces.ts";

const space = (patch: Partial<Space>): Space => ({
  id: "s",
  name: "Notes on Kyoto",
  color: "blue",
  query: { text: "kyoto", kind: "note" },
  kind: "smart",
  position: 1,
  createdAt: 0,
  updatedAt: 0,
  ...patch,
});

test("an edited Smart Space search keeps the stored kind and never saves an empty search", () => {
  expect(editedSpaceQuery(space({}), "  osaka ")).toEqual({ text: "osaka", kind: "note" });
  // Emptied, unchanged, or on a Regular Space: nothing is written.
  expect(editedSpaceQuery(space({}), "   ")).toBeNull();
  expect(editedSpaceQuery(space({}), "kyoto ")).toBeNull();
  expect(editedSpaceQuery(space({ kind: "regular", query: {} }), "osaka")).toBeNull();
  expect(editedSpaceQuery(space({ query: {} }), "mountain")).toEqual({ text: "mountain" });
});
