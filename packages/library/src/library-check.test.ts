import { afterEach, expect, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { appSchema, checkLibrary } from "./library-check.ts";
import { openDatabase } from "./storage/schema.ts";

const roots: string[] = [];
const temporaryRoot = () => {
  const root = mkdtempSync(join(tmpdir(), "inkling-check-"));
  roots.push(root);
  return root;
};
afterEach(() => {
  for (const root of roots.splice(0)) rmSync(root, { recursive: true, force: true });
});

test("a check counts what a library holds and repeats none of it", () => {
  const path = join(temporaryRoot(), "library.sqlite3");
  const { db } = openDatabase(path, { syncToDisk: false });
  for (const [id, archived] of [
    ["a", 0],
    ["b", 1],
  ] as const)
    db.prepare(
      `INSERT INTO items (id, kind, title, body, source_url, created_at, updated_at, archived)
       VALUES (?, 'url', 'Private title', 'private note', 'https://private.example', 1, 1, ?)`,
    ).run(id, archived);
  for (const [id, page] of [
    ["1", "https://private.example/a"],
    ["2", "https://private.example/b"],
  ])
    db.prepare(
      `INSERT INTO jobs (id, item_id, kind, status, error_message, created_at)
       VALUES (?, 'a', 'enrich_url', 'failed', ?, 1)`,
    ).run(id, `could not read ${page}`);

  // The app may be running: the check reads beside its open connection.
  const check = checkLibrary(path);
  db.close();
  expect(check).toMatchObject({
    opened: true,
    schema: appSchema,
    integrity: "ok",
    contents: {
      items: [{ name: "url", count: 2 }],
      archived: 1,
      jobs: [{ name: "failed", count: 2 }],
      failures: [{ name: "enrich_url: could not read …", count: 2 }],
    },
  });
  expect(JSON.stringify(check).toLowerCase()).not.toContain("private");
});

test("a library from another version of inkling is not called broken", () => {
  const path = join(temporaryRoot(), "library.sqlite3");
  const db = new DatabaseSync(path);
  db.exec(`CREATE TABLE things (id TEXT); PRAGMA user_version = ${appSchema + 5}`);
  db.close();
  const check = checkLibrary(path);
  expect(check).toMatchObject({ opened: true, schema: appSchema + 5, integrity: "ok" });
  expect(check.opened && "reason" in check.contents).toBe(true);
});

test("a file that is no library, or is not there, is a reason and not a crash", () => {
  const root = temporaryRoot();
  const path = join(root, "library.sqlite3");
  expect(checkLibrary(path).opened).toBe(false);
  writeFileSync(path, "not a database, but longer than the header SQLite looks for in a file");
  const check = checkLibrary(path);
  expect(check.opened).toBe(false);
  expect(JSON.stringify(check)).not.toContain(root);
});
