// Libraries as older inklings left them, opened by the Rust service and by the TypeScript one. Both
// must leave the same tables, indexes, triggers and rows.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import type { ChildProcess } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync } from "node:fs";
import { rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { openDatabase } from "../../packages/library/src/storage/schema.ts";
import { binary, open, schemaOf, startRustIn, step, until } from "./services.ts";

const itemsBefore = (columns = "") => `CREATE TABLE items (
  id TEXT PRIMARY KEY NOT NULL, kind TEXT NOT NULL, title TEXT, description TEXT, ${columns}
  source_url TEXT, source_label TEXT, local_asset_path TEXT, thumbnail_path TEXT,
  metadata TEXT NOT NULL DEFAULT '{}', created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
  archived INTEGER NOT NULL DEFAULT 0, favorite INTEGER NOT NULL DEFAULT 0);
  CREATE INDEX idx_items_active_updated ON items (archived, updated_at DESC);
  CREATE INDEX idx_items_kind ON items (kind);`;

const items = `INSERT INTO items
    (id, kind, title, description, source_url, metadata, created_at, updated_at) VALUES
  ('note', 'note', 'A note', 'Its words', 'https://example.com/cited', '{}', 1, 1),
  ('blank', 'note', 'Blank', '  ', NULL, '{"tags":["gone"]}', 2, 2),
  ('empty', 'note', 'Empty', NULL, NULL, '{"tags":null,"text":"kept"}', 3, 3),
  ('page', 'article', 'Page', NULL, ' HTTPS://www.Example.com:443/essay/?utm_source=x&b=2#top ',
    '{"html":"<p>markup</p>","text":"plain","imported":{"tags":["theirs"]}}', 4, 4),
  ('video', 'video', 'Video', NULL, 'https://youtu.be/dQw4w9WgXcQ?t=4', '{}', 5, 5),
  ('odd', 'url', 'Odd', NULL, 'not a url', '{}', 6, 6),
  ('file', 'url', 'File', NULL, 'file:///etc/hosts', '{}', 7, 7),
  ('quote', 'quote', 'Words', NULL, 'HTTPS://Example.com:443/story#comments',
    '{"quoteText":" Zitat „ä“ \\u2028 \\"x\\" "}', 8, 8),
  ('titled', 'quote', 'Only a title', NULL, NULL, '{"quoteText":5}', 9, 9),
  ('badly-cited', 'quote', 'Badly cited', NULL, 'nowhere', '{}', 10, 10),
  ('broken', 'quote', 'Broken', NULL, '', 'not json', 11, 11),
  ('shot', 'image', 'Screenshot_20240131-235959.png', NULL, NULL,
    '{"screenshotHash":"a","fileName":"Screenshot_20240131-235959.png"}', 12, 12),
  ('undated', 'image', 'grab.png', NULL, NULL,
    '{"screenshotHash":"b","fileName":"grab.png"}', 1700000000000, 13),
  ('renamed', 'image', 'My screen', NULL, NULL,
    '{"screenshotHash":"c","fileName":"Screenshot 2024-01-31.png"}', 14, 14);`;

const spaces = `CREATE TABLE spaces (
    id TEXT PRIMARY KEY NOT NULL, name TEXT NOT NULL, color TEXT NOT NULL DEFAULT 'blue',
    query TEXT NOT NULL DEFAULT '{}', position INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
  INSERT INTO spaces (id, name, query, created_at, updated_at) VALUES
    ('tagged', 'Tagged', '{"text":"kept","tag":"gone"}', 1, 1), ('bad', 'Bad', 'not json', 2, 2);`;

const jobs = `CREATE TABLE jobs (id TEXT PRIMARY KEY NOT NULL, item_id TEXT NOT NULL,
    kind TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending',
    retry_count INTEGER NOT NULL DEFAULT 0, max_retries INTEGER NOT NULL DEFAULT 3,
    error_message TEXT, created_at INTEGER NOT NULL, started_at INTEGER, completed_at INTEGER);
  INSERT INTO jobs (id, item_id, kind, status, created_at) VALUES
    ('done', 'page', 'thumbnail', 'completed', 1);`;

const ocr = "ocr_text TEXT NOT NULL DEFAULT '',";
const body = "body TEXT NOT NULL DEFAULT '', body_format TEXT NOT NULL DEFAULT 'md',";

/** The index before version 11: an updated item got a new index row, found by its id. */
const oldIndex = `CREATE VIRTUAL TABLE items_fts USING fts5(
    item_id UNINDEXED, title, description, source_label, ocr_text, metadata, body);
  CREATE TABLE old_trigger_fired (id TEXT);
  CREATE TRIGGER items_fts_after_insert AFTER INSERT ON items BEGIN
    INSERT INTO items_fts(item_id, title, metadata) VALUES (new.id, new.title, new.metadata);
  END;
  CREATE TRIGGER items_fts_after_update AFTER UPDATE ON items BEGIN
    INSERT INTO old_trigger_fired VALUES (new.id);
  END;`;

const dropIndex = `DROP TRIGGER items_fts_after_insert; DROP TRIGGER items_fts_after_update;
  DROP TRIGGER items_fts_after_delete; DROP TABLE items_fts; DROP TABLE items_fts_vocab;`;
const withoutNotes = `${dropIndex} ALTER TABLE items DROP COLUMN note;`;
const withoutFingerprints = `${withoutNotes} DROP INDEX idx_items_content_fingerprint;
  ALTER TABLE items DROP COLUMN content_fingerprint;`;
const withoutKeys = `${withoutFingerprints} DROP INDEX idx_items_url_key;
  DROP INDEX idx_items_content_hash; ALTER TABLE items DROP COLUMN url_key;
  ALTER TABLE items DROP COLUMN content_hash; DROP TABLE item_image_fingerprints;`;

/** How to make each library: from nothing, or `current`, from one this inkling made. */
const libraries: Record<string, { current?: true; sql: string }> = {
  "a new one": { sql: "" },
  "version 1": { sql: `${itemsBefore()} ${items} PRAGMA user_version = 1;` },
  "version 7": { sql: `${itemsBefore(ocr)} ${spaces} ${jobs} ${items} PRAGMA user_version = 7;` },
  "version 10": {
    sql: `${itemsBefore(ocr + body)} ${spaces} ${oldIndex} ${items} PRAGMA user_version = 10;`,
  },
  "version 11": {
    current: true,
    sql: `${withoutKeys} ${items}
      UPDATE items SET body = 'Written' WHERE id = 'note';
      INSERT INTO spaces (id, name, query, created_at, updated_at) VALUES
        ('tagged', 'Tagged', '{"tag":"gone"}', 1, 1);
      PRAGMA user_version = 11;`,
  },
  "version 12": { current: true, sql: `${withoutKeys} ${items} PRAGMA user_version = 12;` },
  "version 13": { current: true, sql: `${withoutFingerprints} ${items} PRAGMA user_version = 13;` },
  "version 14": { current: true, sql: `${withoutNotes} ${items} PRAGMA user_version = 14;` },
  "this version, with an item missing from its index": {
    current: true,
    sql: `${items} DELETE FROM items_fts WHERE rowid = 1; DELETE FROM app_settings;`,
  },
  "this version, with screenshots an earlier build imported": { current: true, sql: items },
};

const names = Object.keys(libraries);

function read(directory: string) {
  const db = new DatabaseSync(join(directory, "library.sqlite3"));
  try {
    const all = (sql: string) => db.prepare(sql).all() as Record<string, unknown>[];
    return {
      version: all("PRAGMA user_version"),
      schema: schemaOf(all),
      columns: all(`SELECT t.name AS "table", c.name, c.type, c."notnull", c.dflt_value
        FROM sqlite_schema t, pragma_table_info(t.name) c WHERE t.type = 'table'
          AND t.name NOT LIKE 'items_fts%' ORDER BY t.name, c.name`),
      items: all("SELECT * FROM items ORDER BY id"),
      spaces: all("SELECT * FROM spaces ORDER BY id"),
      jobs: all("SELECT * FROM jobs ORDER BY id"),
      fired: all("SELECT name FROM sqlite_schema WHERE name = 'old_trigger_fired'").length
        ? all("SELECT * FROM old_trigger_fired")
        : [],
    };
  } finally {
    db.close();
  }
}

describe.skipIf(!binary)("the Rust library service, on an older library", () => {
  let root: string;
  const children: ChildProcess[] = [];
  const at = (name: string, side: string) => join(root, `${names.indexOf(name)}-${side}`);

  beforeAll(async () => {
    root = mkdtempSync(join(tmpdir(), "inkling-schema-"));
    for (const name of names) {
      const { current, sql } = libraries[name]!;
      const typescript = at(name, "typescript");
      mkdirSync(typescript);
      const path = join(typescript, "library.sqlite3");
      if (sql) {
        if (current) openDatabase(path).db.close();
        const old = new DatabaseSync(path);
        old.exec(sql);
        old.close();
      }
      cpSync(typescript, at(name, "rust"), { recursive: true });
      openDatabase(path).db.close();
      children.push(startRustIn(at(name, "rust")));
    }
  }, 60_000);

  afterAll(async () => {
    for (const child of children) {
      if (child.exitCode !== null || child.signalCode !== null) continue;
      const gone = new Promise((exited) => child.once("exit", exited));
      child.kill();
      await gone;
    }
    await rm(root, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  });

  test.each(names)(
    "%s",
    async (name) => {
      const app = await step("connecting", open(at(name, "rust")));
      try {
        const rust = read(at(name, "rust"));
        expect(rust).toEqual(read(at(name, "typescript")));
        expect(rust.fired).toEqual([]);

        const db = new DatabaseSync(join(at(name, "rust"), "library.sqlite3"));
        try {
          const left = db.prepare(`SELECT COUNT(*) AS items FROM items i
          LEFT JOIN items_fts f ON f.rowid = i.rowid WHERE f.item_id IS NOT i.id`);
          await step(
            "indexing",
            until(() => left.get()?.items === 0),
          );
        } finally {
          db.close();
        }
      } finally {
        await app.close();
      }
    },
    30_000,
  );
});
