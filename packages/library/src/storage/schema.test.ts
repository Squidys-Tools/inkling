import { afterAll, afterEach, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { Effect } from "effect";
import { SqlClient } from "effect/sql";
import {
  closeAll,
  closeDatabase,
  count,
  ids,
  removeTemporaryRoots,
  temporaryRoot,
  trackDatabase,
  closeLibrary,
  trackedLibrary,
} from "./test-helpers.ts";
import { openDatabase, SCHEMA_VERSION } from "./schema.ts";
import { importedScreenshotsSql } from "./screenshot-title.ts";

afterEach(closeAll);
afterAll(removeTemporaryRoots);

test("v7 libraries migrate note bodies, Space kind, jobs, and FTS to the current schema", async () => {
  const databasePath = join(temporaryRoot(), "v7.sqlite3");
  const db = trackDatabase(new DatabaseSync(databasePath));
  db.exec(`
    CREATE TABLE items (
      id TEXT PRIMARY KEY NOT NULL, kind TEXT NOT NULL, title TEXT, description TEXT,
      source_url TEXT, source_label TEXT, local_asset_path TEXT, thumbnail_path TEXT,
      ocr_text TEXT NOT NULL DEFAULT '', metadata TEXT NOT NULL DEFAULT '{}',
      created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
      archived INTEGER NOT NULL DEFAULT 0, favorite INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE spaces (
      id TEXT PRIMARY KEY NOT NULL, name TEXT NOT NULL, color TEXT NOT NULL DEFAULT 'blue',
      query TEXT NOT NULL DEFAULT '{}', position INTEGER NOT NULL DEFAULT 0,
      created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
    );
    CREATE TABLE jobs (id TEXT PRIMARY KEY NOT NULL, item_id TEXT NOT NULL, kind TEXT NOT NULL,
      status TEXT NOT NULL DEFAULT 'pending', retry_count INTEGER NOT NULL DEFAULT 0,
      max_retries INTEGER NOT NULL DEFAULT 3, error_message TEXT, created_at INTEGER NOT NULL,
      started_at INTEGER, completed_at INTEGER);
    INSERT INTO items (id, kind, title, description, created_at, updated_at)
      VALUES ('legacy-note', 'note', 'Legacy', 'Old body', 1, 1);
    INSERT INTO spaces (id, name, created_at, updated_at)
      VALUES ('legacy-space', 'Old Space', 1, 1);
    PRAGMA user_version = 7;
  `);
  closeDatabase(db);

  const migrated = await trackedLibrary(databasePath);
  expect(migrated.status().schemaVersion).toBe(SCHEMA_VERSION);
  expect(await migrated.getItemContent("legacy-note")).toEqual({
    id: "legacy-note",
    body: "Old body",
    bodyFormat: "md",
  });
  expect((await migrated.getSpace("legacy-space"))?.kind).toBe("smart");
  expect(ids(await migrated.searchItems("Old"))).toEqual(["legacy-note"]);
  const pragma = (library: typeof migrated, name: string) =>
    library.run(
      Effect.gen(function* () {
        const sql = yield* SqlClient.SqlClient;
        return (yield* sql.unsafe(`PRAGMA ${name}`))[0];
      }),
    );
  expect(await pragma(migrated, "busy_timeout")).toEqual({ timeout: 5000 });
  // Tests skip disk syncs; a library that syncs keeps SQLite's FULL (2) on its connection.
  expect(await pragma(migrated, "synchronous")).toEqual({ synchronous: 0 });
  const syncing = await trackedLibrary(databasePath, { syncToDisk: true });
  expect(await pragma(syncing, "synchronous")).toEqual({ synchronous: 2 });
  // A library created in rollback-journal mode moves to WAL when it opens.
  expect(await pragma(syncing, "journal_mode")).toEqual({ journal_mode: "wal" });
});

// A library saved by a newer app must survive an older app untouched, not be
// "migrated" down to a schema that drops what the newer one stored.
test("a library from a newer schema is refused without writing to it", async () => {
  const databasePath = join(temporaryRoot(), "newer.sqlite3");
  const db = new DatabaseSync(databasePath);
  db.exec(`CREATE TABLE items (id TEXT PRIMARY KEY, future_column TEXT);
    INSERT INTO items VALUES ('kept', 'from the future');
    PRAGMA user_version = ${SCHEMA_VERSION + 1};`);
  db.close();
  const before = readFileSync(databasePath);

  expect(() => openDatabase(databasePath)).toThrow("saved by a newer version of inkling");
  await expect(trackedLibrary(databasePath)).rejects.toThrow("saved by a newer version of inkling");
  expect(readFileSync(databasePath).equals(before)).toBe(true);
  const after = trackDatabase(new DatabaseSync(databasePath, { readOnly: true }));
  expect(after.prepare("PRAGMA user_version").get()).toEqual({ user_version: SCHEMA_VERSION + 1 });
  expect(after.prepare("SELECT name FROM sqlite_master WHERE type = 'table'").all()).toEqual([
    { name: "items" },
  ]);
});

// Both versions indexed raw metadata JSON, so each must rebuild its index on open.
test.each([9, 10])(
  "a v%i library rebuilds its search index on item rowids, without article markup, skipping the old trigger",
  async (version) => {
    const databasePath = join(temporaryRoot(), `v${version}.sqlite3`);
    const db = trackDatabase(new DatabaseSync(databasePath));
    db.exec(`
    CREATE TABLE items (
      id TEXT PRIMARY KEY NOT NULL, kind TEXT NOT NULL, title TEXT, description TEXT,
      body TEXT NOT NULL DEFAULT '', body_format TEXT NOT NULL DEFAULT 'md', source_url TEXT,
      source_label TEXT, local_asset_path TEXT, thumbnail_path TEXT,
      ocr_text TEXT NOT NULL DEFAULT '', metadata TEXT NOT NULL DEFAULT '{}',
      created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
      archived INTEGER NOT NULL DEFAULT 0, favorite INTEGER NOT NULL DEFAULT 0
    );
    CREATE VIRTUAL TABLE items_fts USING fts5(
      item_id UNINDEXED, title, description, source_label, ocr_text, metadata, body
    );
    CREATE TABLE old_trigger_fired (id TEXT);
    CREATE TRIGGER items_fts_after_insert AFTER INSERT ON items BEGIN
      INSERT INTO items_fts(item_id, title, metadata) VALUES (new.id, new.title, new.metadata);
    END;
    CREATE TRIGGER items_fts_after_update AFTER UPDATE ON items BEGIN
      DELETE FROM items_fts WHERE item_id = old.id;
      INSERT INTO items_fts(item_id, title, metadata) VALUES (new.id, new.title, new.metadata);
      INSERT INTO old_trigger_fired VALUES (new.id);
    END;
    INSERT INTO items (id, kind, title, metadata, created_at, updated_at) VALUES
      ('first', 'note', 'alpha', '{"html":"<p>markupword</p>","text":"plainword"}', 1, 1),
      ('second', 'note', 'bravo', '{}', 1, 1), ('third', 'note', 'charlie', '{}', 1, 1);
    -- The old trigger gives an updated item a new index rowid, so the two tables drift apart.
    UPDATE items SET title = 'bravo renamed' WHERE id = 'second';
    DELETE FROM old_trigger_fired;
    PRAGMA user_version = ${version};
  `);
    closeDatabase(db);

    const migrated = await trackedLibrary(databasePath);
    expect(migrated.db.prepare("SELECT COUNT(*) AS fired FROM old_trigger_fired").get()).toEqual({
      fired: 0,
    });
    expect(
      migrated.db
        .prepare(
          `SELECT i.id FROM items i JOIN items_fts f ON f.rowid = i.rowid AND f.item_id = i.id
         ORDER BY i.id`,
        )
        .all()
        .map((row) => row.id),
    ).toEqual(["first", "second", "third"]);
    expect(ids(await migrated.searchItems("renamed"))).toEqual(["second"]);
    expect(ids(await migrated.searchItems("plainword"))).toEqual(["first"]);
    expect(ids(await migrated.searchItems("markupword"))).toEqual([]);
  },
);

test("a v11 library loses its tags, their search index words and tag filters", async () => {
  const databasePath = join(temporaryRoot(), "v11.sqlite3");
  const seed = await trackedLibrary(databasePath);
  const tagged = await seed.createNote({ title: "Tagged", body: "keptword" });
  const space = await seed.createSpace({ name: "Kept", query: { text: "keptword" } });
  if (!tagged) throw new Error("note was not saved");
  await closeLibrary(seed);
  const old = trackDatabase(new DatabaseSync(databasePath));
  // As v11 left it: tags in metadata and in the item's index row, and a tag filter on a Space.
  old.exec(`
    UPDATE items SET metadata = '{"tags":["oldtagword"],"text":"textword"}' WHERE id = '${tagged.id}';
    UPDATE items_fts SET metadata = 'oldtagword textword'
      WHERE rowid = (SELECT rowid FROM items WHERE id = '${tagged.id}');
    INSERT INTO items (id, kind, title, metadata, created_at, updated_at)
      VALUES ('broken', 'note', 'Broken', 'not json', 1, 1);
    UPDATE spaces SET query = '{"text":"keptword","tag":"oldtagword"}' WHERE id = '${space.id}';
    PRAGMA user_version = 11;
  `);
  closeDatabase(old);

  const migrated = await trackedLibrary(databasePath);
  expect((await migrated.getItem(tagged.id))?.metadata).toEqual({ text: "textword" });
  expect((await migrated.getItem("broken"))?.title).toBe("Broken");
  expect((await migrated.getSpace(space.id))?.query).toEqual({ text: "keptword" });
  expect(ids(await migrated.searchItems("oldtagword"))).toEqual([]);
  expect(ids(await migrated.searchItems("textword"))).toEqual([tagged.id]);
  expect(ids(await migrated.listSpaceItems(space.id))).toEqual([tagged.id]);
  migrated.db.exec("INSERT INTO items_fts(items_fts) VALUES('integrity-check')");
});

test("a v12 library keys its saved pages, so capturing one again answers it", async () => {
  const databasePath = join(temporaryRoot(), "v12.sqlite3");
  await closeLibrary(await trackedLibrary(databasePath));
  const old = trackDatabase(new DatabaseSync(databasePath));
  // As v12 left it: no capture keys, no fingerprints.
  old.exec(`
    DROP INDEX idx_items_url_key; DROP INDEX idx_items_content_hash;
    ALTER TABLE items DROP COLUMN url_key; ALTER TABLE items DROP COLUMN content_hash;
    DROP TABLE item_image_fingerprints;
    INSERT INTO items (id, kind, title, source_url, created_at, updated_at) VALUES
      ('page', 'article', 'Saved page', 'https://example.com/essay/?utm_source=x', 1, 1),
      ('quote', 'quote', 'Cited', 'https://example.com/cited', 2, 2),
      ('odd', 'url', 'Odd', 'not a url', 3, 3);
    PRAGMA user_version = 12;
  `);
  closeDatabase(old);

  const migrated = await trackedLibrary(databasePath);
  expect(
    migrated.db.prepare("SELECT id, url_key, content_hash FROM items ORDER BY id").all(),
  ).toEqual([
    { id: "odd", url_key: null, content_hash: null },
    { id: "page", url_key: "example.com/essay", content_hash: null },
    { id: "quote", url_key: null, content_hash: null },
  ]);
  expect(await migrated.captureUrl({ sourceUrl: "https://example.com/essay" })).toMatchObject({
    id: "page",
    _tag: "existing",
    title: "Saved page",
  });
  expect((await migrated.captureUrl({ sourceUrl: "https://example.com/cited" }))._tag).toBe(
    "created",
  );
});

test("an upgraded library opens with a partial index that builds behind writes and survives a restart", async () => {
  const databasePath = join(temporaryRoot(), "v9.sqlite3");
  const seed = await trackedLibrary(databasePath);
  const made = [];
  for (let index = 0; index < 45; index += 1) {
    made.push(await seed.createNote({ title: `Waiting ${index}`, body: `backlogword ${index}` }));
  }
  const [first, second] = made;
  if (!first || !second) throw new Error("notes were not saved");
  await closeLibrary(seed);
  const old = trackDatabase(new DatabaseSync(databasePath));
  old.exec("DROP TABLE items_fts; PRAGMA user_version = 9;");
  closeDatabase(old);

  const library = await trackedLibrary(databasePath, { leaveSearchIndexPending: true });
  expect(library.status().searchIndexing).toBe(true);
  expect(ids(await library.searchItems("backlogword"))).toEqual([]);

  // Saved, edited and deleted while the index is missing: each is right when it finishes.
  const saved = await library.createNote({ title: "During", body: "savedword" });
  await library.updateItem({ id: first.id, title: "editedword" });
  await library.archiveItem(second.id, true);
  await library.deleteItem(second.id);
  expect(ids(await library.searchItems("savedword"))).toEqual([saved?.id]);
  expect(ids(await library.searchItems("editedword"))).toEqual([first.id]);
  await closeLibrary(library);

  // A quit partway through keeps its place: the setting is still there, and nothing is doubled.
  const partial = trackDatabase(new DatabaseSync(databasePath));
  expect(
    partial.prepare("SELECT value FROM app_settings WHERE key = 'search_index_pending'").get(),
  ).toEqual({ value: "1" });
  closeDatabase(partial);
  const resumed = await trackedLibrary(databasePath, { leaveSearchIndexPending: true });
  expect(resumed.status().searchIndexing).toBe(true);
  await resumed.buildSearchIndex();
  expect(resumed.status().searchIndexing).toBe(false);
  expect(ids(await resumed.searchItems("backlogword"))).toHaveLength(44);
  expect(
    resumed.db
      .prepare(
        `SELECT (SELECT COUNT(*) FROM items) AS items, (SELECT COUNT(*) FROM items_fts) AS indexed,
           (SELECT COUNT(*) FROM items i JOIN items_fts f ON f.rowid = i.rowid AND f.item_id = i.id) AS aligned,
           (SELECT COUNT(*) FROM app_settings WHERE key = 'search_index_pending') AS pending`,
      )
      .get(),
  ).toEqual({ items: 45, indexed: 45, aligned: 45, pending: 0 });
  resumed.db.exec("INSERT INTO items_fts(items_fts) VALUES('integrity-check')");
});

test("the search index follows indexed columns only and each write touches only its own row", async () => {
  const library = await trackedLibrary(join(temporaryRoot(), "library.sqlite3"));
  const note = await library.createNote({ title: "Original", body: "keepsake" });
  const other = await library.createNote({ title: "Neighbor", body: "bystander" });
  if (!note || !other) throw new Error("notes were not saved");
  const write = (assignment: string) => {
    const totalChanges = () =>
      Number(library.db.prepare("SELECT total_changes() AS total").get()?.total);
    const before = totalChanges();
    library.db.prepare(`UPDATE items SET ${assignment} WHERE id = ?`).run(note.id);
    return totalChanges() - before;
  };
  expect(library.db.prepare("SELECT rowid FROM items_fts WHERE item_id = ?").get(note.id)).toEqual(
    library.db.prepare("SELECT rowid FROM items WHERE id = ?").get(note.id),
  );

  // total_changes counts trigger writes, so 1 means the item changed and its index row did not.
  for (const assignment of [
    "archived = 1",
    "archived = 0",
    "favorite = 1",
    "thumbnail_path = 'assets/items/x/thumbnail.webp'",
    "updated_at = 99",
    "title = title, description = description, metadata = metadata, body = body, note = note",
  ]) {
    expect(write(assignment)).toBe(1);
  }

  for (const [column, value, word] of [
    ["title", "'titleword'", "titleword"],
    ["description", "'descriptionword'", "descriptionword"],
    ["source_label", "'labelword'", "labelword"],
    ["ocr_text", "'ocrword'", "ocrword"],
    ["metadata", `'{"text":"metadataword"}'`, "metadataword"],
    ["body", "'bodyword'", "bodyword"],
    ["note", "'noteword'", "noteword"],
  ]) {
    write(`${column} = ${value}`);
    expect(ids(await library.searchItems(word))).toEqual([note.id]);
  }
  expect(ids(await library.searchItems("keepsake"))).toEqual([]);
  expect(ids(await library.searchItems("bystander"))).toEqual([other.id]);

  // SQLite reuses the highest rowid after a delete, so the new row must not inherit the old index.
  library.db.prepare("DELETE FROM items WHERE id = ?").run(other.id);
  expect(ids(await library.searchItems("bystander"))).toEqual([]);
  const next = await library.createNote({ title: "Newcomer", body: "arrival" });
  if (!next) throw new Error("note was not saved");
  expect(ids(await library.searchItems("arrival"))).toEqual([next.id]);
  expect(ids(await library.searchItems("bodyword"))).toEqual([note.id]);
});

test("a v13 library fingerprints notes and quotes without merging existing duplicates", async () => {
  const databasePath = join(temporaryRoot(), "v13.sqlite3");
  await closeLibrary(await trackedLibrary(databasePath));
  const old = trackDatabase(new DatabaseSync(databasePath));
  if (
    old.prepare("SELECT 1 FROM pragma_table_info('items') WHERE name = 'content_fingerprint'").get()
  ) {
    old.exec(
      "DROP INDEX IF EXISTS idx_items_content_fingerprint; ALTER TABLE items DROP COLUMN content_fingerprint",
    );
  }
  old.exec(`
    INSERT INTO items (id, kind, title, description, body, body_format, source_url, metadata,
      created_at, updated_at) VALUES
      ('note-first', 'note', 'First copy', NULL, 'same exact body', 'md', NULL, '{}', 1, 1),
      ('note-copy', 'note', 'Second copy', NULL, 'same exact body', 'md', NULL, '{}', 2, 2),
      ('quote', 'quote', 'Repeated words', NULL, '', 'md', 'HTTPS://Example.com:443/story#comments',
        '{"quoteText":"Repeated words"}', 3, 3),
      ('other-note', 'note', 'Other', NULL, 'different body', 'md', NULL, '{}', 4, 4);
    PRAGMA user_version = 13;
  `);
  closeDatabase(old);

  const migrated = await trackedLibrary(databasePath);
  expect(migrated.status().schemaVersion).toBe(SCHEMA_VERSION);
  const rows = migrated.db
    .prepare("SELECT id, content_fingerprint FROM items ORDER BY id")
    .all() as { id: string; content_fingerprint: string | null }[];
  expect(rows).toHaveLength(4);
  for (const row of rows) expect(row.content_fingerprint).toMatch(/^[0-9a-f]{64}$/u);
  const fingerprintOf = (id: string) => rows.find((row) => row.id === id)?.content_fingerprint;
  expect(fingerprintOf("note-first")).toBe(fingerprintOf("note-copy"));
  expect(fingerprintOf("note-first")).not.toBe(fingerprintOf("other-note"));
  expect(count(migrated, "items")).toBe(4);

  expect(await migrated.createNote({ body: "same exact body" })).toMatchObject({
    id: "note-first",
    _tag: "existing",
  });
  expect(
    await migrated.createQuote({
      body: " Repeated words ",
      sourceUrl: "https://example.com/story",
    }),
  ).toMatchObject({ id: "quote", _tag: "existing" });
  expect(count(migrated, "items")).toBe(4);
});

test("a v14 library gains an empty note on every item and rebuilds its index to search notes", async () => {
  const databasePath = join(temporaryRoot(), "v14.sqlite3");
  await closeLibrary(await trackedLibrary(databasePath));
  const old = trackDatabase(new DatabaseSync(databasePath));
  // As v14 left it: no note column, and an index without one.
  old.exec(`
    DROP TRIGGER items_fts_after_insert; DROP TRIGGER items_fts_after_update;
    DROP TRIGGER items_fts_after_delete; DROP TABLE items_fts; DROP TABLE items_fts_vocab;
    ALTER TABLE items DROP COLUMN note;
    CREATE VIRTUAL TABLE items_fts USING fts5(
      item_id UNINDEXED, title, description, source_label, ocr_text, metadata, body
    );
    INSERT INTO items (id, kind, title, description, created_at, updated_at) VALUES
      ('photo', 'image', 'IMG_2041', 'shoreline', 1, 1);
    INSERT INTO items_fts (rowid, item_id, title, description)
      SELECT rowid, id, title, description FROM items;
    PRAGMA user_version = 14;
  `);
  closeDatabase(old);

  const migrated = await trackedLibrary(databasePath, { leaveSearchIndexPending: true });
  expect(migrated.status().searchIndexing).toBe(true);
  await migrated.buildSearchIndex();
  expect((await migrated.getItem("photo"))?.note).toBe("");
  expect(ids(await migrated.searchItems("shoreline"))).toEqual(["photo"]);
  await migrated.updateItem({ id: "photo", note: "the pier at dusk" });
  expect(ids(await migrated.searchItems("pier"))).toEqual(["photo"]);
  migrated.db.exec("INSERT INTO items_fts(items_fts) VALUES('integrity-check')");
});

// These run on every open: a plan that reads every item's text slows each launch as the library grows.
test("the checks on every open read indexes, not every item", () => {
  const { db } = openDatabase(join(temporaryRoot(), "plans.sqlite3"));
  trackDatabase(db);
  const plan = (sql: string) =>
    (db.prepare(`EXPLAIN QUERY PLAN ${sql}`).all() as { detail: string }[])
      .map((row) => row.detail)
      .join("; ");
  expect(plan(importedScreenshotsSql)).toContain("USING INDEX idx_items_screenshot_hash");
  // setupFts counts the index's size rows; it falls back to the index itself only without them.
  expect(db.prepare("SELECT COUNT(*) AS count FROM items_fts_docsize").get()).toEqual({ count: 0 });
});

test("an index missing an item is rebuilt on the next open", () => {
  const databasePath = join(temporaryRoot(), "drift.sqlite3");
  const first = openDatabase(databasePath).db;
  first.exec(`INSERT INTO items (id, kind, title, created_at, updated_at)
    VALUES ('a', 'note', 'first', 1, 1), ('b', 'note', 'second', 1, 1)`);
  first.exec("DELETE FROM items_fts WHERE item_id = 'b'");
  first.close();
  const { db } = openDatabase(databasePath);
  trackDatabase(db);
  expect(
    db.prepare("SELECT value FROM app_settings WHERE key = 'search_index_pending'").get(),
  ).toEqual({ value: "1" });
});
