import { randomUUID } from "node:crypto";
import { Effect, Predicate, Schema } from "effect";
import {
  type CreateSpaceInput,
  type SpaceQuery,
  SpaceColor,
  type Space,
  type UpdateSpaceInput,
} from "@inkling/contracts";
import { IMAGE_MODEL } from "@inkling/contracts/jobs";
import {
  mentionsSubject,
  smartSpaceSubjects,
  visualSubjects,
} from "@inkling/ingestion/photo-subjects";
import type { Fragment } from "effect/sql/Statement";
import type { StorageContext } from "./context.ts";
import { cardFromRow, type ItemRow, qualifiedItemColumns, readCursor, readItem } from "./rows.ts";
import { changes, clampLimit, nonEmpty, parseJson } from "./shared.ts";
import { invalidInput, itemNotFound, spaceNotFound } from "./errors.ts";
import { escapeFtsQuery, type makeSearch, type QueryVector, sqlLikePattern } from "./search.ts";
import {
  decodeVector,
  interfaceLabel,
  labelImage,
  otherSubjects,
  type SubjectVectors,
} from "./visual-subject.ts";

type SpaceRow = {
  id: string;
  name: string;
  color: SpaceColor;
  query: string;
  kind: Space["kind"];
  position: number;
  created_at: number;
  updated_at: number;
  item_count?: number | null;
};

type Member = { item_id: string; at: number };
type DeletedSpace = { space: SpaceRow; members: readonly Member[]; excluded: readonly Member[] };

function spaceFromRow(row: SpaceRow): Space {
  return {
    id: row.id,
    name: row.name,
    color: row.color,
    query: parseJson<SpaceQuery>(row.query, {}),
    kind: row.kind,
    position: row.position,
    createdAt: row.created_at,
    updatedAt: row.updated_at,
    ...(row.kind === "regular" && row.item_count != null ? { itemCount: row.item_count } : {}),
  };
}

export const validateSmartQuery = Effect.fnUntraced(function* (query: unknown = {}) {
  if (!Predicate.isObject(query)) return yield* invalidInput("Space query must be an object");
  const clean = Effect.fnUntraced(function* (value: unknown, field: string, max: number) {
    if (value == null) return undefined;
    if (typeof value !== "string") return yield* invalidInput(`${field} must be text`);
    const trimmed = value.trim();
    if (Buffer.byteLength(trimmed) > max)
      return yield* invalidInput(`${field} must be at most ${max} characters`);
    return trimmed || undefined;
  });
  return {
    text: yield* clean(query.text, "text", 512),
    kind: yield* clean(query.kind, "kind", 32),
  };
});

const normalizeSpaceName = Effect.fnUntraced(function* (name: string) {
  const normalized = name.trim();
  if (!normalized) return yield* invalidInput("space name cannot be empty");
  if (Buffer.byteLength(normalized) > 80)
    return yield* invalidInput("space name must be at most 80 characters");
  return normalized;
});

// A Regular Space pages by when each item was added, newest first.
const MemberCursor = Schema.Tuple([Schema.Finite, Schema.String]);
const decodeMemberCursor = Schema.decodeUnknownOption(Schema.fromJsonString(MemberCursor));

// A Smart Space is a ranked search, so it answers with its best matches in one
// page of at most this many cards; `total` still counts every match.
const SMART_SPACE_CAP = 200;

export function normalizeSpaceColor(color: unknown): SpaceColor {
  const normalized = nonEmpty(color)?.toLowerCase();
  return SpaceColor.literals.find((value) => value === normalized) ?? "blue";
}

export function makeSpaces(ctx: StorageContext, search: ReturnType<typeof makeSearch>) {
  const { sql } = ctx;

  const listSpaces = () =>
    sql<SpaceRow>`SELECT spaces.*, COALESCE(membership.item_count, 0) AS item_count FROM spaces
      LEFT JOIN (
        SELECT s.space_id, COUNT(*) AS item_count FROM space_items s
        JOIN items i ON i.id = s.item_id WHERE i.archived = 0 GROUP BY s.space_id
      ) membership ON membership.space_id = spaces.id
      ORDER BY spaces.position, spaces.created_at`.pipe(
      Effect.map((rows) => rows.map(spaceFromRow)),
    );

  const getSpace = (id: string) =>
    sql<SpaceRow>`SELECT * FROM spaces WHERE id = ${id}`.pipe(
      Effect.map(([row]) => (row ? spaceFromRow(row) : null)),
    );
  const writtenSpace = (id: string) =>
    getSpace(id).pipe(
      Effect.flatMap((space) => (space ? Effect.succeed(space) : Effect.fail(spaceNotFound(id)))),
    );

  const createSpace = Effect.fnUntraced(function* (input: CreateSpaceInput) {
    const name = yield* normalizeSpaceName(input.name);
    const kind = input.kind ?? "smart";
    const query = kind === "regular" ? {} : yield* validateSmartQuery(input.query);
    const id = randomUUID();
    const now = Date.now();
    const [{ next }] = yield* sql<{ next: number }>`SELECT COALESCE(MAX(position), 0) + 1 AS next
      FROM spaces`;
    yield* sql`INSERT INTO spaces (id, name, color, query, kind, position, created_at, updated_at)
      VALUES (${id}, ${name}, ${normalizeSpaceColor(input.color)}, ${JSON.stringify(query)}, ${kind},
      ${next}, ${now}, ${now})`;
    return yield* writtenSpace(id);
  });

  const updateSpace = Effect.fnUntraced(function* (input: UpdateSpaceInput) {
    if (input.query != null) {
      const space = yield* getSpace(input.id);
      if (space?.kind === "regular")
        return yield* invalidInput("a Regular Space has no search query to change");
      if (!space) return yield* spaceNotFound(input.id);
    }
    const query =
      input.query == null ? null : JSON.stringify(yield* validateSmartQuery(input.query));
    const name = input.name == null ? null : yield* normalizeSpaceName(input.name);
    const color = input.color == null ? null : normalizeSpaceColor(input.color);
    const updated = yield* sql`UPDATE spaces SET name = COALESCE(${name}, name),
      color = COALESCE(${color}, color), query = COALESCE(${query}, query),
      position = COALESCE(${input.position ?? null}, position), updated_at = ${Date.now()}
      WHERE id = ${input.id}`.raw;
    if (!changes(updated)) return yield* spaceNotFound(input.id);
    return yield* writtenSpace(input.id);
  });

  // What a delete removed, so Undo can put it back; memory only, newest few.
  const deleted = new Map<string, DeletedSpace>();

  const deleteSpace = (id: string) =>
    sql.withTransaction(
      Effect.gen(function* () {
        const [space] = yield* sql<SpaceRow>`SELECT * FROM spaces WHERE id = ${id}`;
        if (!space) return yield* spaceNotFound(id);
        const members = yield* sql<Member>`SELECT item_id, added_at AS at FROM space_items
          WHERE space_id = ${id}`;
        const excluded = yield* sql<Member>`SELECT item_id, excluded_at AS at
          FROM space_exclusions WHERE space_id = ${id}`;
        yield* sql`DELETE FROM space_items WHERE space_id = ${id}`;
        yield* sql`DELETE FROM space_exclusions WHERE space_id = ${id}`;
        yield* sql`DELETE FROM spaces WHERE id = ${id}`;
        deleted.set(id, { space, members, excluded });
        while (deleted.size > 5) deleted.delete(deleted.keys().next().value!);
      }),
    );

  const restoreSpace = (id: string) =>
    sql.withTransaction(
      Effect.gen(function* () {
        const saved = deleted.get(id);
        if (!saved) return yield* spaceNotFound(id);
        const { space, members, excluded } = saved;
        // A Space created since may hold the old position; equal positions cannot be swapped.
        yield* sql`INSERT INTO spaces (id, name, color, query, kind, position, created_at, updated_at)
          SELECT ${space.id}, ${space.name}, ${space.color}, ${space.query}, ${space.kind},
          CASE WHEN EXISTS (SELECT 1 FROM spaces WHERE position = ${space.position})
            THEN (SELECT MAX(position) + 1 FROM spaces) ELSE ${space.position} END,
          ${space.created_at}, ${Date.now()}`;
        // Items deleted since the Space was are left out.
        yield* sql`INSERT INTO space_items (space_id, item_id, added_at)
          SELECT ${id}, json_extract(m.value, '$.item_id'), json_extract(m.value, '$.at') FROM json_each(${JSON.stringify(members)}) m
          JOIN items i ON i.id = json_extract(m.value, '$.item_id')`;
        yield* sql`INSERT INTO space_exclusions (space_id, item_id, excluded_at)
          SELECT ${id}, json_extract(m.value, '$.item_id'), json_extract(m.value, '$.at') FROM json_each(${JSON.stringify(excluded)}) m
          JOIN items i ON i.id = json_extract(m.value, '$.item_id')`;
        deleted.delete(id);
        return yield* listSpaces();
      }),
    );

  const swapSpacePositions = Effect.fnUntraced(function* (firstId: string, secondId: string) {
    if (firstId === secondId) {
      if (!(yield* getSpace(firstId))) return yield* spaceNotFound(firstId);
      return yield* listSpaces();
    }
    const rows = yield* sql<{ id: string; position: number }>`SELECT id, position FROM spaces
      WHERE id IN (${firstId}, ${secondId})`;
    const first = rows.find((row) => row.id === firstId);
    const second = rows.find((row) => row.id === secondId);
    if (!first) return yield* spaceNotFound(firstId);
    if (!second) return yield* spaceNotFound(secondId);
    yield* sql`UPDATE spaces SET position = CASE id WHEN ${firstId} THEN ${second.position}
      WHEN ${secondId} THEN ${first.position} ELSE position END, updated_at = ${Date.now()}
      WHERE id IN (${firstId}, ${secondId})`;
    return yield* listSpaces();
  });

  const memberPage = Effect.fnUntraced(function* (
    id: string,
    cursor: string | null,
    limit: number,
  ) {
    const after = yield* readCursor(decodeMemberCursor, cursor);
    const rows = yield* sql<ItemRow & { added_at: number }>`SELECT
      ${sql.literal(qualifiedItemColumns)}, s.added_at
      FROM space_items s JOIN items i ON i.id = s.item_id
      WHERE s.space_id = ${id} AND i.archived = 0
      ${after ? sql`AND (s.added_at < ${after[0]} OR (s.added_at = ${after[0]} AND i.id > ${after[1]}))` : sql.literal("")}
      ORDER BY s.added_at DESC, i.id LIMIT ${limit + 1}`;
    const [{ total }] = yield* sql<{ total: number }>`SELECT COUNT(*) AS total
      FROM space_items s JOIN items i ON i.id = s.item_id
      WHERE s.space_id = ${id} AND i.archived = 0`;
    const page = rows.slice(0, limit);
    const last = page.at(-1);
    return {
      cards: page.map(cardFromRow),
      next:
        rows.length > limit && last
          ? JSON.stringify([last.added_at, last.id] satisfies typeof MemberCursor.Type)
          : null,
      total,
    };
  });

  // Photos labelled one of the subjects by their vision vector, best first, then
  // photos with no vector to judge (not analyzed yet, or no model to label with)
  // whose title, description or OCR name one.
  const subjectMatches = Effect.fnUntraced(function* (
    spaceId: string,
    subjects: string[],
    cap: number,
    prompts: SubjectVectors | null,
  ) {
    // Every label must compete, or a screenshot or a fox could win "cat" by default.
    const labels = [...visualSubjects, interfaceLabel, ...otherSubjects];
    const labelled =
      prompts && labels.every((label) => prompts.get(label)?.length) ? prompts : null;
    const rows = yield* sql<
      ItemRow & { embedding_dimension: number | null; embedding_vector: Uint8Array | null }
    >`
      SELECT ${sql.literal(qualifiedItemColumns)},
      e.dimension AS embedding_dimension, e.vector AS embedding_vector
      FROM items i LEFT JOIN item_embeddings e
        ON e.item_id = i.id AND e.kind = 'image' AND e.model = ${IMAGE_MODEL}
      WHERE i.archived = 0 AND i.kind = 'image'
      AND NOT EXISTS (SELECT 1 FROM space_exclusions x WHERE x.space_id = ${spaceId} AND x.item_id = i.id)
      ORDER BY i.updated_at DESC, i.created_at DESC`;
    const wanted = new Set(subjects);
    const byPixels: { row: ItemRow; score: number }[] = [];
    const byText: ItemRow[] = [];
    for (const row of rows) {
      const image =
        labelled && row.embedding_vector && row.embedding_dimension
          ? decodeVector(row.embedding_vector, row.embedding_dimension)
          : null;
      const best = labelled && image ? labelImage(image, labelled) : null;
      if (best && wanted.has(best.label)) {
        byPixels.push({ row, score: best.score });
        continue;
      }
      // Title, description and OCR count only when the pixels cannot be judged:
      // a screenshot named cat.png is not a cat photo.
      if (
        !best &&
        mentionsSubject([row.title ?? "", row.description ?? "", row.ocr_text].join(" "), subjects)
      )
        byText.push(row);
    }
    byPixels.sort((left, right) => right.score - left.score);
    const matches = [...byPixels.map(({ row }) => row), ...byText];
    return { cards: matches.slice(0, cap).map(cardFromRow), total: matches.length };
  });

  const smartMatches = Effect.fnUntraced(function* (
    space: Space,
    cap: number,
    queryVector: QueryVector,
    subjectVectors: SubjectVectors | null,
  ) {
    const query = space.query;
    const subjects = smartSpaceSubjects(space);
    if (subjects) return yield* subjectMatches(space.id, subjects, cap, subjectVectors);
    const text = nonEmpty(query.text);
    const clauses: Fragment[] = [
      sql`i.archived = 0`,
      sql`NOT EXISTS (
      SELECT 1 FROM space_exclusions x WHERE x.space_id = ${space.id} AND x.item_id = i.id)`,
    ];
    let rankedCandidates: ReturnType<typeof cardFromRow>[] | null = null;
    if (text && queryVector?.length) {
      const excluded = yield* sql<{ item_id: string }>`SELECT item_id FROM space_exclusions
        WHERE space_id = ${space.id}`;
      rankedCandidates = yield* search.searchItems(
        text,
        SMART_SPACE_CAP,
        queryVector,
        excluded.map((row) => row.item_id),
      );
      if (!rankedCandidates.length) return { cards: [], total: 0 };
      const ids = JSON.stringify(rankedCandidates.map((item) => item.id));
      clauses.push(sql`i.id IN (SELECT value FROM json_each(${ids}))`);
    } else if (text && ctx.fts5Enabled) {
      const match = escapeFtsQuery(text);
      if (!match) return { cards: [], total: 0 };
      clauses.push(sql`i.rowid IN (SELECT rowid FROM items_fts WHERE items_fts MATCH ${match})`);
    } else if (text) {
      clauses.push(search.likeClause(sqlLikePattern(text), "i."));
    }
    const kind = nonEmpty(query.kind);
    if (kind) {
      clauses.push(
        kind.toLowerCase() === "article"
          ? sql`i.kind IN ('url', 'article')`
          : sql`lower(i.kind) = lower(${kind})`,
      );
    }
    const where = sql.and(clauses);
    const [{ total }] = yield* sql<{ total: number }>`SELECT COUNT(*) AS total FROM items i
      WHERE ${where}`;
    const rows = yield* sql<ItemRow>`SELECT ${sql.literal(qualifiedItemColumns)} FROM items i
      WHERE ${where} ORDER BY i.updated_at DESC, i.created_at DESC
      LIMIT ${rankedCandidates ? SMART_SPACE_CAP : cap}`;
    if (rankedCandidates) {
      const matchingIds = new Set(rows.map((row) => row.id));
      return {
        cards: rankedCandidates.filter((item) => matchingIds.has(item.id)).slice(0, cap),
        total,
      };
    }
    return { cards: rows.map(cardFromRow), total };
  });

  /** One page of a Space: keyset pages for a Regular Space, the capped ranked matches for a Smart one. */
  const spaceCardsPage = Effect.fnUntraced(function* (
    id: string,
    cursor: string | null,
    limit: number,
    queryVector: QueryVector = null,
    subjectVectors: SubjectVectors | null = null,
  ) {
    const space = yield* getSpace(id);
    if (!space) return yield* spaceNotFound(id);
    if (space.kind === "regular") return yield* memberPage(id, cursor, clampLimit(limit, 100, 200));
    const { cards, total } = yield* smartMatches(
      space,
      SMART_SPACE_CAP,
      queryVector,
      subjectVectors,
    );
    return { cards: cursor == null ? cards : [], next: null, total };
  });

  const listSpaceItems = Effect.fnUntraced(function* (
    id: string,
    limit = 100,
    queryVector: QueryVector = null,
    subjectVectors: SubjectVectors | null = null,
  ) {
    const space = yield* getSpace(id);
    if (!space) return yield* spaceNotFound(id);
    const cap = clampLimit(limit, 100, SMART_SPACE_CAP);
    if (space.kind === "regular") return (yield* memberPage(id, null, cap)).cards;
    return (yield* smartMatches(space, cap, queryVector, subjectVectors)).cards;
  });

  // Picks ids first, so the random sort never carries whole rows.
  const cardsInOrder = Effect.fnUntraced(function* (ids: readonly string[]) {
    if (!ids.length) return [];
    const rows = yield* sql<ItemRow>`SELECT ${sql.literal(qualifiedItemColumns)} FROM items i
      WHERE i.id IN (SELECT value FROM json_each(${JSON.stringify(ids)}))`;
    const byId = new Map(rows.map((row) => [row.id, row]));
    return ids.flatMap((id) => {
      const row = byId.get(id);
      return row ? [cardFromRow(row)] : [];
    });
  });

  /**
   * Up to `limit` distinct unarchived items in random order, from the whole library or
   * from one Space. A Smart Space draws from the matches it shows.
   */
  const shuffleCards = Effect.fnUntraced(function* (
    spaceId: string | null,
    limit: number,
    queryVector: QueryVector = null,
    subjectVectors: SubjectVectors | null = null,
  ) {
    const cap = clampLimit(limit, 20, 100);
    if (spaceId == null) {
      const rows = yield* sql<{ id: string }>`SELECT id FROM items WHERE archived = 0
        ORDER BY random() LIMIT ${cap}`;
      return yield* cardsInOrder(rows.map((row) => row.id));
    }
    const space = yield* getSpace(spaceId);
    if (!space) return yield* spaceNotFound(spaceId);
    if (space.kind === "regular") {
      const rows = yield* sql<{ id: string }>`SELECT i.id FROM space_items s
        JOIN items i ON i.id = s.item_id WHERE s.space_id = ${spaceId} AND i.archived = 0
        ORDER BY random() LIMIT ${cap}`;
      return yield* cardsInOrder(rows.map((row) => row.id));
    }
    const { cards } = yield* smartMatches(space, SMART_SPACE_CAP, queryVector, subjectVectors);
    const pool = [...cards];
    for (let index = pool.length - 1; index > 0; index--) {
      const other = Math.floor(Math.random() * (index + 1));
      [pool[index], pool[other]] = [pool[other], pool[index]];
    }
    return pool.slice(0, cap);
  });

  /** The ids of the items a Space shows. A Smart Space runs its search. */
  const spaceItemIds = Effect.fnUntraced(function* (
    id: string,
    queryVector: QueryVector = null,
    subjectVectors: SubjectVectors | null = null,
  ) {
    const space = yield* getSpace(id);
    if (!space) return yield* spaceNotFound(id);
    if (space.kind !== "regular")
      return (yield* smartMatches(space, SMART_SPACE_CAP, queryVector, subjectVectors)).cards.map(
        (card) => card.id,
      );
    const rows = yield* sql<{ id: string }>`SELECT item_id AS id FROM space_items
      WHERE space_id = ${id}`;
    return rows.map((row) => row.id);
  });

  const addSpaceItem = Effect.fnUntraced(function* (spaceId: string, itemId: string) {
    const space = yield* getSpace(spaceId);
    if (!space) return yield* spaceNotFound(spaceId);
    if (!(yield* readItem(ctx, itemId))) return yield* itemNotFound(itemId);
    yield* sql.withTransaction(
      Effect.gen(function* () {
        yield* sql`DELETE FROM space_exclusions WHERE space_id = ${spaceId} AND item_id = ${itemId}`;
        if (space.kind === "regular")
          yield* sql`INSERT OR IGNORE INTO space_items (space_id, item_id, added_at)
          VALUES (${spaceId}, ${itemId}, ${Date.now()})`;
      }),
    );
  });

  const removeSpaceItem = Effect.fnUntraced(function* (spaceId: string, itemId: string) {
    const space = yield* getSpace(spaceId);
    if (!space) return yield* spaceNotFound(spaceId);
    if (!(yield* readItem(ctx, itemId))) return yield* itemNotFound(itemId);
    if (space.kind === "regular")
      yield* sql`DELETE FROM space_items WHERE space_id = ${spaceId} AND item_id = ${itemId}`;
    else
      yield* sql`INSERT OR IGNORE INTO space_exclusions (space_id, item_id, excluded_at)
        VALUES (${spaceId}, ${itemId}, ${Date.now()})`;
  });

  // The ids go in as one JSON value to stay under SQLite's parameter limit. Unknown items are
  // skipped, and the answer is the ids whose place in the Space changed, which an undo reverses.
  const addSpaceItems = Effect.fnUntraced(function* (
    spaceId: string,
    itemIds: ReadonlyArray<string>,
  ) {
    const space = yield* getSpace(spaceId);
    if (!space) return yield* spaceNotFound(spaceId);
    const ids = JSON.stringify(itemIds);
    const now = Date.now();
    return yield* sql.withTransaction(
      Effect.gen(function* () {
        const allowed = yield* sql<{ item_id: string }>`DELETE FROM space_exclusions
          WHERE space_id = ${spaceId} AND item_id IN (SELECT value FROM json_each(${ids}))
          RETURNING item_id`;
        if (space.kind !== "regular") return allowed.map((row) => row.item_id);
        const added = yield* sql<{ item_id: string }>`INSERT OR IGNORE INTO space_items
          (space_id, item_id, added_at)
          SELECT ${spaceId}, id, ${now} FROM items
          WHERE id IN (SELECT value FROM json_each(${ids}))
          RETURNING item_id`;
        return added.map((row) => row.item_id);
      }),
    );
  });

  const removeSpaceItems = Effect.fnUntraced(function* (
    spaceId: string,
    itemIds: ReadonlyArray<string>,
  ) {
    const space = yield* getSpace(spaceId);
    if (!space) return yield* spaceNotFound(spaceId);
    const ids = JSON.stringify(itemIds);
    const removed =
      space.kind === "regular"
        ? yield* sql<{ item_id: string }>`DELETE FROM space_items
          WHERE space_id = ${spaceId} AND item_id IN (SELECT value FROM json_each(${ids}))
          RETURNING item_id`
        : yield* sql<{ item_id: string }>`INSERT OR IGNORE INTO space_exclusions
          (space_id, item_id, excluded_at)
          SELECT ${spaceId}, id, ${Date.now()} FROM items
          WHERE id IN (SELECT value FROM json_each(${ids}))
          RETURNING item_id`;
    return removed.map((row) => row.item_id);
  });

  const listSpaceExclusions = (itemId: string) =>
    sql<{ space_id: string }>`SELECT space_id FROM space_exclusions WHERE item_id = ${itemId}`.pipe(
      Effect.map((rows) => rows.map((row) => row.space_id)),
    );

  const listItemSpaces = (itemId: string) =>
    sql<{ id: string }>`SELECT s.id FROM space_items m JOIN spaces s ON s.id = m.space_id
      WHERE m.item_id = ${itemId} ORDER BY s.position, s.created_at`.pipe(
      Effect.map((rows) => rows.map((row) => row.id)),
    );

  return {
    listSpaces,
    getSpace,
    createSpace,
    updateSpace,
    deleteSpace,
    restoreSpace,
    swapSpacePositions,
    spaceCardsPage,
    listSpaceItems,
    shuffleCards,
    addSpaceItem,
    removeSpaceItem,
    addSpaceItems,
    removeSpaceItems,
    listItemSpaces,
    spaceItemIds,
    listSpaceExclusions,
  };
}
