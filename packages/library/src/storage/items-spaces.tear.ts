import { rmSync } from "node:fs";
import { join } from "node:path";
import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { openTestLibrary, type TestLibrary } from "./test-library.ts";

type Act =
  | { op: "capture"; key: number }
  | { op: "archive"; itemSlot: number; archived: boolean }
  | { op: "deleteItem"; itemSlot: number }
  | { op: "createSpace"; key: number }
  | { op: "deleteSpace"; spaceSlot: number }
  | { op: "restoreSpace"; spaceSlot: number }
  | { op: "membership"; mode: "add" | "remove"; itemSlot: number; spaceSlot: number };

type Reply =
  | { status: "missing-target" }
  | { status: "error"; message: string }
  | { status: "ok"; op: "capture"; tag: string }
  | { status: "ok"; op: "archive"; archived: boolean }
  | { status: "ok"; op: "deleteItem" }
  | { status: "ok"; op: "createSpace"; position: number }
  | { status: "ok"; op: "deleteSpace" }
  | { status: "ok"; op: "restoreSpace" }
  | { status: "ok"; op: "membership" };

type Snapshot = {
  itemCount: number;
  spaceCount: number;
  positions: number[];
};

type App = { library: TestLibrary; deletedSpaceIds: string[] };

const captures = [
  { kind: "note", body: "exactly these words" },
  { kind: "note", body: "exactly these words" },
  { kind: "note", body: "a different note" },
  { kind: "quote", body: "quoted words", sourceUrl: "https://example.com/story" },
  { kind: "url", sourceUrl: "https://example.com/article?id=1" },
] as const;

function readId(row: unknown) {
  if (typeof row !== "object" || row === null || !("id" in row) || typeof row.id !== "string") {
    throw new Error("a storage row did not have a string id");
  }
  return row.id;
}

function readCount(row: unknown) {
  if (typeof row !== "object" || row === null || !("count" in row)) {
    throw new Error("a count query did not return a count");
  }
  const count = row.count;
  if (typeof count !== "number" && typeof count !== "bigint") {
    throw new Error("a count query returned a non-numeric count");
  }
  return Number(count);
}

function readPosition(row: unknown) {
  if (
    typeof row !== "object" ||
    row === null ||
    !("position" in row) ||
    typeof row.position !== "number"
  ) {
    throw new Error("a space row did not have a numeric position");
  }
  return row.position;
}

function countRows(library: TestLibrary, query: string, ...parameters: string[]) {
  return readCount(library.db.prepare(query).get(...parameters));
}

function idsIn(library: TestLibrary, table: "items" | "spaces", where = "") {
  const rows: unknown[] = library.db
    .prepare(`SELECT id FROM ${table} ${where} ORDER BY rowid`)
    .all();
  return rows.map(readId);
}

function itemAt(library: TestLibrary, slot: number) {
  const ids = idsIn(library, "items");
  return ids.length ? ids[slot % ids.length] : null;
}

function spaceAt(library: TestLibrary, slot: number) {
  const ids = idsIn(library, "spaces");
  return ids.length ? ids[slot % ids.length] : null;
}

function cleanError(error: unknown) {
  const message = error instanceof Error ? error.message : String(error);
  return message.replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/gi, "<id>");
}

async function capture(library: TestLibrary, key: number) {
  const input = captures[key % captures.length];
  if (input.kind === "note") return library.createNote({ body: input.body });
  if (input.kind === "quote") {
    return library.createQuote({ body: input.body, sourceUrl: input.sourceUrl });
  }
  return library.captureUrl({ sourceUrl: input.sourceUrl, captureSource: "tear" });
}

function resetStorage(dataDir: string) {
  const databasePath = join(dataDir, "library.sqlite3");
  for (const suffix of ["", "-wal", "-shm", "-journal"]) {
    rmSync(databasePath + suffix, { force: true });
  }
  rmSync(join(dataDir, "assets"), { recursive: true, force: true });
  return databasePath;
}

const storage = host<App, Act, Reply, Snapshot>({
  open: async (ctx) => ({
    library: await openTestLibrary(resetStorage(ctx.dataDir)),
    deletedSpaceIds: [],
  }),
  act: async ({ library, deletedSpaceIds }, action) => {
    try {
      switch (action.op) {
        case "capture": {
          const outcome = await capture(library, action.key);
          return { status: "ok", op: "capture", tag: outcome._tag };
        }
        case "archive": {
          const id = itemAt(library, action.itemSlot);
          if (!id) return { status: "missing-target" };
          const item = await library.archiveItem(id, action.archived);
          return { status: "ok", op: "archive", archived: item.archived };
        }
        case "deleteItem": {
          const id = itemAt(library, action.itemSlot);
          if (!id) return { status: "missing-target" };
          await library.deleteItem(id);
          return { status: "ok", op: "deleteItem" };
        }
        case "createSpace": {
          const kind = action.key === 2 ? "smart" : "regular";
          const space = await library.createSpace({
            name: `Space ${action.key}`,
            kind,
            query: kind === "smart" ? { text: "exactly" } : {},
          });
          return { status: "ok", op: "createSpace", position: space.position };
        }
        case "deleteSpace": {
          const id = spaceAt(library, action.spaceSlot);
          if (!id) return { status: "missing-target" };
          await library.deleteSpace(id);
          deletedSpaceIds.push(id);
          return { status: "ok", op: "deleteSpace" };
        }
        case "restoreSpace": {
          if (!deletedSpaceIds.length) return { status: "missing-target" };
          const id = deletedSpaceIds[action.spaceSlot % deletedSpaceIds.length];
          await library.restoreSpace(id);
          const index = deletedSpaceIds.indexOf(id);
          if (index >= 0) deletedSpaceIds.splice(index, 1);
          return { status: "ok", op: "restoreSpace" };
        }
        case "membership": {
          const itemId = itemAt(library, action.itemSlot);
          const spaceId = spaceAt(library, action.spaceSlot);
          if (!itemId || !spaceId) return { status: "missing-target" };
          if (action.mode === "add") await library.addSpaceItem(spaceId, itemId);
          else await library.removeSpaceItem(spaceId, itemId);
          return { status: "ok", op: "membership" };
        }
      }
    } catch (error) {
      return { status: "error", message: cleanError(error) };
    }
  },
  observe: ({ library }) => {
    const positions = library.db
      .prepare("SELECT position FROM spaces ORDER BY rowid")
      .all()
      .map(readPosition)
      .sort((a, b) => a - b);
    return {
      itemCount: countRows(library, "SELECT COUNT(*) AS count FROM items"),
      spaceCount: countRows(library, "SELECT COUNT(*) AS count FROM spaces"),
      positions,
    };
  },
  close: async ({ library }) => {
    await library.close();
  },
});

export default test<Act, undefined, { storage: typeof storage }>({
  id: "items-spaces-lifecycle",
  maxSteps: 12,
  concurrency: 2,
  hosts: { storage },
  choices(w): Choice<Act>[] {
    const choices: Choice<Act>[] = [
      choice<Act>({ op: "capture", key: 0 }, 4),
      choice<Act>({ op: "capture", key: 1 }, 4),
      choice<Act>({ op: "capture", key: 2 }, 3),
      choice<Act>({ op: "capture", key: 3 }, 2),
      choice<Act>({ op: "capture", key: 4 }, 2),
      choice<Act>({ op: "createSpace", key: 0 }, 5),
      choice<Act>({ op: "createSpace", key: 1 }, 5),
      choice<Act>({ op: "createSpace", key: 2 }, 3),
    ];
    if (w.snapshots.storage.itemCount > 0) {
      choices.push(
        choice<Act>({ op: "archive", itemSlot: 0, archived: true }, 4),
        choice<Act>({ op: "archive", itemSlot: 1, archived: true }, 3),
        choice<Act>({ op: "archive", itemSlot: 0, archived: false }, 3),
        choice<Act>({ op: "archive", itemSlot: 1, archived: false }, 2),
        choice<Act>({ op: "deleteItem", itemSlot: 0 }, 1),
        choice<Act>({ op: "deleteItem", itemSlot: 1 }, 1),
      );
    }
    if (w.snapshots.storage.spaceCount > 0) {
      choices.push(
        choice<Act>({ op: "deleteSpace", spaceSlot: 0 }, 2),
        choice<Act>({ op: "deleteSpace", spaceSlot: 1 }, 1),
      );
    }
    if (w.apps.storage.deletedSpaceIds.length > 0) {
      choices.push(
        choice<Act>({ op: "restoreSpace", spaceSlot: 0 }, 4),
        choice<Act>({ op: "restoreSpace", spaceSlot: 1 }, 2),
      );
    }
    if (w.snapshots.storage.itemCount > 0 && w.snapshots.storage.spaceCount > 0) {
      choices.push(
        choice<Act>({ op: "membership", mode: "add", itemSlot: 0, spaceSlot: 0 }, 5),
        choice<Act>({ op: "membership", mode: "add", itemSlot: 1, spaceSlot: 0 }, 4),
        choice<Act>({ op: "membership", mode: "add", itemSlot: 0, spaceSlot: 1 }, 3),
        choice<Act>({ op: "membership", mode: "remove", itemSlot: 0, spaceSlot: 0 }, 2),
        choice<Act>({ op: "membership", mode: "remove", itemSlot: 1, spaceSlot: 1 }, 1),
      );
    }
    return choices;
  },
  act(w, action) {
    w.hosts.storage.send(action);
  },
  reply(_w, sent, reply: Reply) {
    if (reply.status === "ok") {
      assert(
        reply.op === sent.action.op,
        "reply-op-matches-action",
        `${sent.action.op} received a reply for ${reply.op}`,
      );
      return;
    }
    if (reply.status === "missing-target") {
      assert(
        sent.action.op !== "capture" && sent.action.op !== "createSpace",
        "missing-target-shape",
        `${sent.action.op} cannot run out of targets before it starts`,
      );
      return;
    }
    const itemMissing = reply.message === "item not found: <id>";
    const spaceMissing = reply.message === "space not found: <id>";
    const expected =
      ((sent.action.op === "archive" || sent.action.op === "deleteItem") && itemMissing) ||
      (sent.action.op === "membership" && (itemMissing || spaceMissing)) ||
      ((sent.action.op === "deleteSpace" || sent.action.op === "restoreSpace") && spaceMissing);
    assert(
      expected,
      "expected-storage-error",
      `${sent.action.op} failed unexpectedly: ${reply.message}`,
    );
  },
  async check(w) {
    const { library } = w.apps.storage;
    const duplicatePositions = countRows(
      library,
      `SELECT COUNT(*) AS count FROM (
        SELECT position FROM spaces GROUP BY position HAVING COUNT(*) > 1
      )`,
    );
    assert(
      duplicatePositions === 0,
      "space-positions-unique",
      `${duplicatePositions} positions are shared by more than one space`,
    );

    const orphanedMembershipRows = countRows(
      library,
      `SELECT (
        (SELECT COUNT(*) FROM space_items s LEFT JOIN spaces sp ON sp.id = s.space_id
          WHERE sp.id IS NULL) +
        (SELECT COUNT(*) FROM space_items s LEFT JOIN items i ON i.id = s.item_id
          WHERE i.id IS NULL) +
        (SELECT COUNT(*) FROM space_exclusions x LEFT JOIN spaces sp ON sp.id = x.space_id
          WHERE sp.id IS NULL) +
        (SELECT COUNT(*) FROM space_exclusions x LEFT JOIN items i ON i.id = x.item_id
          WHERE i.id IS NULL)
      ) AS count`,
    );
    let mismatchedSpaces = 0;
    const regularSpaces = idsIn(library, "spaces", "WHERE kind = 'regular'");
    const listedSpaces = await library.listSpaces();
    for (const spaceId of regularSpaces) {
      const visibleMembers = countRows(
        library,
        `SELECT COUNT(*) AS count FROM space_items s JOIN items i ON i.id = s.item_id
          WHERE s.space_id = ? AND i.archived = 0`,
        spaceId,
      );
      const cards = await library.listSpaceItems(spaceId);
      const listed = listedSpaces.find((space) => space.id === spaceId);
      if (cards.length !== visibleMembers || listed?.itemCount !== visibleMembers) {
        mismatchedSpaces += 1;
      }
    }
    assert(
      orphanedMembershipRows === 0 && mismatchedSpaces === 0,
      "space-membership-integrity",
      `${orphanedMembershipRows} orphaned membership rows, ${mismatchedSpaces} spaces with a visible-count mismatch`,
    );

    const duplicateCaptures = countRows(
      library,
      `SELECT (
        (SELECT COUNT(*) FROM (
          SELECT content_fingerprint FROM items WHERE content_fingerprint IS NOT NULL
          GROUP BY content_fingerprint HAVING COUNT(*) > 1
        )) +
        (SELECT COUNT(*) FROM (
          SELECT url_key FROM items WHERE url_key IS NOT NULL
          GROUP BY url_key HAVING COUNT(*) > 1
        ))
      ) AS count`,
    );
    assert(
      duplicateCaptures === 0,
      "capture-identity-unique",
      `${duplicateCaptures} capture identity keys are duplicated`,
    );
  },
});
