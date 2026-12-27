import { describeError, scrub } from "@inkling/rpc-electron/log-text";
import { DatabaseSync } from "node:sqlite";
import { SCHEMA_VERSION, searchIndexPendingKey } from "./storage/schema-version.ts";

type Count = { name: string; count: number };
export type LibraryCheck =
  | { opened: false; reason: string }
  | {
      opened: true;
      schema: number;
      /** What SQLite says of the file: "ok", or the first problems it found. */
      integrity: string;
      /** Or why they could not be counted: damage, or a schema this code does not know. */
      contents: LibraryContents | { reason: string };
    };
type LibraryContents = {
  items: Count[];
  archived: number;
  jobs: Count[];
  failures: Count[];
  searchIndexPending: boolean;
};

export const appSchema = SCHEMA_VERSION;

const explain = (error: unknown) => {
  const { name, code, message } = describeError(error);
  return [name, code && `(${code})`, message].filter(Boolean).join(" ");
};

function readContents(db: DatabaseSync): LibraryContents {
  const rows = (sql: string) => db.prepare(sql).all() as Record<string, unknown>[];
  const counts = (sql: string) =>
    rows(sql).map(({ name, count }) => ({ name: scrub(String(name)), count: Number(count) }));
  const failures = new Map<string, number>();
  for (const { kind, error, count } of rows(`SELECT kind, error_message AS error,
    COUNT(*) AS count FROM jobs WHERE status = 'failed' GROUP BY kind, error_message`)) {
    // The message names what failed, so two that differ only there are one problem here.
    const name = `${scrub(String(kind))}: ${scrub(String(error ?? "no reason kept"))}`;
    failures.set(name, (failures.get(name) ?? 0) + Number(count));
  }
  return {
    items: counts("SELECT kind AS name, COUNT(*) AS count FROM items GROUP BY kind"),
    archived: Number(rows("SELECT COUNT(*) AS count FROM items WHERE archived = 1")[0]?.count ?? 0),
    jobs: counts("SELECT status AS name, COUNT(*) AS count FROM jobs GROUP BY status"),
    failures: [...failures]
      .map(([name, count]) => ({ name, count }))
      .sort((a, b) => b.count - a.count)
      .slice(0, 10),
    searchIndexPending:
      rows(`SELECT 1 FROM app_settings WHERE key = '${searchIndexPendingKey}'`).length > 0,
  };
}

/**
 * Checks a library's database from outside the app, which may be running or unable to start. It only
 * reads, and answers with counts and SQLite's own words: never a title, a link or a note, because
 * the answer is made to be shared. The library can be from another version than this code.
 */
export function checkLibrary(databasePath: string): LibraryCheck {
  let db: DatabaseSync | undefined;
  try {
    db = new DatabaseSync(databasePath, { readOnly: true });
    db.exec("PRAGMA busy_timeout = 2000");
    const schema = Number(db.prepare("PRAGMA user_version").get()?.user_version);
    const integrity = db
      .prepare("PRAGMA quick_check(5)")
      .all()
      .map((row) => scrub(String(row.quick_check)))
      .join("; ");
    let contents: LibraryContents | { reason: string };
    try {
      contents = readContents(db);
    } catch (error) {
      contents = { reason: explain(error) };
    }
    return { opened: true, schema, integrity, contents };
  } catch (error) {
    return { opened: false, reason: explain(error) };
  } finally {
    db?.close();
  }
}
