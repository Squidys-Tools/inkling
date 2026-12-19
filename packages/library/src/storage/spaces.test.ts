import { afterAll, afterEach, expect, test } from "bun:test";
import { TEXT_MODEL } from "@inkling/contracts/jobs";
import { closeAll, ids, removeTemporaryRoots, temporaryLibrary, vector } from "./test-helpers.ts";

afterEach(closeAll);
afterAll(removeTemporaryRoots);

test("Smart Spaces apply saved filters to hybrid text-search candidates", async () => {
  const { library } = await temporaryLibrary();
  const insert = library.db.prepare(`INSERT INTO items
    (id, kind, title, created_at, updated_at) VALUES (?, ?, ?, ?, ?)`);
  insert.run("space-lexical", "note", "quiet telescope", 1, 30);
  insert.run("space-semantic", "article", "night sky", 2, 20);
  insert.run("space-wrong-kind", "note", "distant galaxy", 3, 10);
  await library.storeEmbedding("space-lexical", "text", TEXT_MODEL, vector([0, 1]), 2);
  await library.storeEmbedding("space-semantic", "text", TEXT_MODEL, vector([1, 0]), 2);
  await library.storeEmbedding("space-wrong-kind", "text", TEXT_MODEL, vector([0.99, 0.1]), 2);
  const space = await library.createSpace({
    name: "Astronomy",
    query: { text: "quiet telescope", kind: "article" },
  });

  expect(ids(await library.listSpaceItems(space.id))).toEqual([]);
  expect(ids(await library.listSpaceItems(space.id, 100, Float32Array.from([1, 0])))).toEqual([
    "space-semantic",
  ]);
});

test("Smart Space predicates are applied before the result limit", async () => {
  const { library } = await temporaryLibrary();
  const insert = library.db.prepare(`INSERT INTO items
    (id, kind, title, created_at, updated_at)
    VALUES (?, ?, ?, ?, ?)`);
  insert.run("newer-text-miss", "article", "Kyoto winter", 30, 30);
  insert.run("newer-kind-miss", "note", "Tokyo summer", 20, 20);
  insert.run("older-match", "url", "Tokyo shrine", 10, 10);
  const space = await library.createSpace({
    name: "Tokyo reading",
    query: { text: "Tokyo", kind: "article" },
  });

  expect(ids(await library.listSpaceItems(space.id, 1))).toEqual(["older-match"]);
});

// regression: a Regular Space answered at most 200 cards with no next page, and
// its count included archived members.
test("a Regular Space pages by when items were added and counts only unarchived members", async () => {
  const { library } = await temporaryLibrary();
  const insert = library.db.prepare(`INSERT INTO items
    (id, kind, title, created_at, updated_at, archived) VALUES (?, 'note', ?, 1, 1, ?)`);
  for (const [id, archived] of [
    ["first", 0],
    ["second", 0],
    ["third", 0],
    ["archived", 1],
  ] as const)
    insert.run(id, id, archived);
  const space = await library.createSpace({ name: "Kept", kind: "regular" });
  for (const id of ["first", "second", "third", "archived"])
    await library.addSpaceItem(space.id, id);
  library.db
    .prepare("UPDATE space_items SET added_at = CASE item_id WHEN 'first' THEN 3 ELSE 2 END")
    .run();

  const first = await library.spaceCardsPage(space.id, null, 2);
  expect(ids(first.cards)).toEqual(["first", "second"]);
  expect(first.total).toBe(3);
  const second = await library.spaceCardsPage(space.id, first.next, 2);
  expect(ids(second.cards)).toEqual(["third"]);
  expect(second).toMatchObject({ next: null, total: 3 });
  expect((await library.listSpaces()).find((listed) => listed.id === space.id)?.itemCount).toBe(3);

  // regression: a malformed cursor was a defect instead of a message the renderer can show.
  await expect(library.spaceCardsPage(space.id, "not json", 2)).rejects.toThrow(
    "page cursor is not valid",
  );
  await expect(library.cardsPage(false, '["not", "a", "key"]', 2)).rejects.toThrow(
    "page cursor is not valid",
  );
});

test("a Smart Space's saved text reads tokens as the search field does", async () => {
  const { library } = await temporaryLibrary();
  const insert = library.db.prepare(`INSERT INTO items
    (id, kind, title, created_at, updated_at) VALUES (?, ?, ?, ?, ?)`);
  insert.run("tea-note", "note", "Green tea", 30, 30);
  insert.run("tea-quote", "quote", "Tea is a hug", 20, 20);
  insert.run("coffee-note", "note", "Coffee beans", 10, 10);
  const teaNotes = await library.createSpace({
    name: "Tea notes",
    query: { text: "type:note tea" },
  });
  const allNotes = await library.createSpace({ name: "Notes", query: { text: "type:notes" } });

  expect(ids(await library.listSpaceItems(teaNotes.id))).toEqual(["tea-note"]);
  expect(ids(await library.listSpaceItems(allNotes.id))).toEqual(["tea-note", "coffee-note"]);
  expect(await library.spaceItemIds(allNotes.id)).toEqual(["tea-note", "coffee-note"]);
});

test("a search inside a Regular Space sees all its unarchived members, past one page", async () => {
  const { library } = await temporaryLibrary();
  const space = await library.createSpace({ name: "Kept", kind: "regular" });
  const insert = library.db.prepare(`INSERT INTO items
    (id, kind, title, created_at, updated_at) VALUES (?, 'note', ?, ?, ?)`);
  for (let index = 0; index < 205; index += 1) {
    insert.run(`kept-${index}`, `kept ${index}`, index, index);
    await library.addSpaceItem(space.id, `kept-${index}`);
  }
  insert.run("outside", "outside", 1, 1);
  await library.archiveItem("kept-0");

  const members = await library.spaceItemIds(space.id);
  expect(members).toHaveLength(204);
  expect(members).not.toContain("kept-0");
  expect(members).not.toContain("outside");
});
