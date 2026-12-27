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

test("filing many skips unknown and filed items, all or none, and its answer undoes it", async () => {
  const { library } = await temporaryLibrary();
  const filed = await library.createNote({ title: "Filed", body: "filed" });
  const loose = await library.createNote({ title: "Loose", body: "loose" });
  const other = await library.createNote({ title: "Other", body: "other" });
  const space = await library.createSpace({ name: "Kept", kind: "regular" });
  await library.addSpaceItem(space.id, filed.id);

  const added = await library.addSpaceItems(space.id, [filed.id, loose.id, "missing"]);
  expect(added).toEqual([loose.id]);
  expect(ids(await library.listSpaceItems(space.id)).sort()).toEqual([filed.id, loose.id].sort());
  // Undo takes out only what the add put in.
  expect(await library.removeSpaceItems(space.id, added)).toEqual([loose.id]);
  expect(ids(await library.listSpaceItems(space.id))).toEqual([filed.id]);
  expect(await library.removeSpaceItems(space.id, [loose.id])).toEqual([]);
  await expect(library.addSpaceItems("no-such-space", [loose.id])).rejects.toThrow();

  library.db.exec(`CREATE TRIGGER refuse_other BEFORE INSERT ON space_items
    WHEN NEW.item_id = '${other.id}' BEGIN SELECT RAISE(ABORT, 'refused'); END`);
  await expect(library.addSpaceItems(space.id, [loose.id, other.id])).rejects.toThrow();
  expect(ids(await library.listSpaceItems(space.id))).toEqual([filed.id]);
});

test("taking many out of a Smart Space excludes them, and adding them back allows them", async () => {
  const { library } = await temporaryLibrary();
  const first = await library.createNote({ title: "quiet one", body: "quiet one" });
  const second = await library.createNote({ title: "quiet two", body: "quiet two" });
  const space = await library.createSpace({ name: "Quiet", query: { text: "quiet" } });

  const removed = await library.removeSpaceItems(space.id, [first.id, second.id, "missing"]);
  expect(removed.sort()).toEqual([first.id, second.id].sort());
  expect(await library.listSpaceItems(space.id)).toEqual([]);
  expect(await library.removeSpaceItems(space.id, [first.id])).toEqual([]);
  expect((await library.addSpaceItems(space.id, removed)).sort()).toEqual(removed.sort());
  expect(ids(await library.listSpaceItems(space.id)).sort()).toEqual(removed.sort());
});

test("shuffle samples distinct unarchived items, capped, from the library or one Space", async () => {
  const { library } = await temporaryLibrary();
  const insert = library.db.prepare(`INSERT INTO items
    (id, kind, title, created_at, updated_at, archived) VALUES (?, 'note', ?, 1, 1, ?)`);
  const active = Array.from({ length: 30 }, (_, index) => `active-${index}`);
  for (const id of active) insert.run(id, id, 0);
  insert.run("archived", "archived", 1);
  insert.run("trip archived", "Kyoto trip", 1);
  insert.run("trip kept", "Kyoto trip", 0);

  const sample = ids(await library.shuffleCards(null, 20));
  expect(sample).toHaveLength(20);
  expect(new Set(sample).size).toBe(20);
  expect(sample).not.toContain("archived");
  // A request past the library's size gets every unarchived item once.
  const everything = ids(await library.shuffleCards(null, 100));
  expect(everything.toSorted()).toEqual([...active, "trip kept"].toSorted());

  const regular = await library.createSpace({ name: "Kept", kind: "regular" });
  for (const id of ["active-1", "active-2", "active-3", "archived"])
    await library.addSpaceItem(regular.id, id);
  expect(ids(await library.shuffleCards(regular.id, 20)).toSorted()).toEqual([
    "active-1",
    "active-2",
    "active-3",
  ]);
  expect(await library.shuffleCards(regular.id, 2)).toHaveLength(2);

  const smart = await library.createSpace({ name: "Kyoto", query: { text: "Kyoto" } });
  expect(ids(await library.shuffleCards(smart.id, 20))).toEqual(["trip kept"]);

  expect(library.shuffleCards("no-such-space", 20)).rejects.toThrow();
});
