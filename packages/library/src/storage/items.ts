import { randomUUID } from "node:crypto";
import { rename, rm } from "node:fs/promises";
import { join } from "node:path";
import { Effect, Schema } from "effect";
import type {
  CaptureUrlInput,
  CreateNoteInput,
  CreateQuoteInput,
  UpdateItemInput,
} from "@inkling/contracts";
import { ITEM_KINDS, itemKind } from "@inkling/ingestion/item-kind";
import { markdownToPlainText } from "@inkling/ingestion/markdown-text";
import type { StorageContext } from "./context.ts";
import { createdCapture, existingCapture, restoredCapture } from "./capture-outcome.ts";
import { pageCards, readCursor, readItem, selectCards, writtenItem } from "./rows.ts";
import {
  adoptSample,
  changes,
  isMissing,
  isSampleSql,
  isSafeItemId,
  markSample,
  type Metadata,
  nonEmpty,
  normalizeHttpUrl,
  noteContentFingerprint,
  pageUrlKey,
  quoteContentFingerprint,
} from "./shared.ts";
import { attempt, invalidInput, itemNotFound } from "./errors.ts";
import { URL_ENRICHMENT_JOB } from "./jobs.ts";

/** 1 for an X post, which shows as a Post card whatever its stored kind. */
const isXPostSql = `CASE
  WHEN NOT json_valid(metadata) THEN 0
  WHEN json_extract(metadata, '$.social.provider') = 'x'
    AND json_type(metadata, '$.social.postUrl') = 'text'
    AND json_extract(metadata, '$.social.postUrl') <> ''
    AND json_type(metadata, '$.social.postId') = 'text'
    AND json_extract(metadata, '$.social.postId') <> '' THEN 1
  ELSE 0
END`;

const BrowseCursor = Schema.Tuple([Schema.Finite, Schema.String]);
// Base64, so that `inkling list` can print one that needs no quoting in any shell.
const decodeBrowseJson = Schema.decodeUnknownOption(Schema.fromJsonString(BrowseCursor));
const decodeBrowseCursor = (cursor: unknown) =>
  decodeBrowseJson(Buffer.from(String(cursor), "base64url").toString());

export function makeItems(ctx: StorageContext) {
  const { sql, jobs } = ctx;
  const getItem = (id: string) => readItem(ctx, id);
  // Archived items too, so their cards update in place; a deleted id is absent.
  // The ids go in as one JSON value to stay under SQLite's parameter limit.
  const getItemCards = (ids: ReadonlyArray<string>) =>
    ids.length === 0
      ? Effect.succeed([])
      : selectCards(ctx, sql`id IN (SELECT value FROM json_each(${JSON.stringify(ids)}))`);
  const isSample = sql.literal(isSampleSql);
  const adopt = (id: string) => adoptSample(sql, id);

  const repeatedTextCapture = Effect.fnUntraced(function* (
    fingerprint: string,
    now: number,
    sample: boolean,
  ) {
    const [found] = yield* sql<{ id: string }>`SELECT id FROM items
      WHERE content_fingerprint = ${fingerprint} ORDER BY archived, created_at LIMIT 1`;
    if (!found) return null;
    if (!sample) yield* adopt(found.id);
    const restored = yield* sql`UPDATE items SET archived = 0, updated_at = ${now}
      WHERE id = ${found.id} AND archived = 1`.raw;
    const item = yield* writtenItem(ctx, found.id);
    return changes(restored) > 0 ? restoredCapture(item) : existingCapture(item);
  });

  // A note's exact body is its identity: leading and trailing whitespace belongs to it.
  const createNote = Effect.fnUntraced(function* (input: CreateNoteInput) {
    const body = input.body;
    if (!body.trim()) return yield* invalidInput("note body cannot be empty");
    const fingerprint = noteContentFingerprint(body);
    const id = randomUUID();
    const now = Date.now();
    return yield* sql.withTransaction(
      Effect.gen(function* () {
        const repeated = yield* repeatedTextCapture(fingerprint, now, input.sample === true);
        if (repeated) return repeated;
        yield* sql`INSERT INTO items (id, kind, title, description, body, body_format, metadata,
          ocr_text, content_fingerprint, created_at, updated_at)
          VALUES (${id}, 'note', ${nonEmpty(input.title)}, ${markdownToPlainText(body)}, ${body}, 'md',
          ${JSON.stringify(markSample(input.metadata, input.sample))}, '', ${fingerprint}, ${now}, ${now})`;
        yield* jobs.enqueue(id, "generate_embedding");
        return createdCapture(yield* writtenItem(ctx, id));
      }),
    );
  });

  const createQuote = Effect.fnUntraced(function* (input: CreateQuoteInput) {
    const body = input.body.trim();
    if (!body) return yield* invalidInput("quote text cannot be empty");
    if (body.length > 2000)
      return yield* invalidInput("quote text must be at most 2000 characters");
    const attribution = nonEmpty(input.attribution);
    if (attribution && attribution.length > 240)
      return yield* invalidInput("quote attribution must be at most 240 characters");
    const sourceUrl = nonEmpty(input.sourceUrl) ? yield* normalizeHttpUrl(input.sourceUrl) : null;
    const sourceLabel = sourceUrl
      ? new URL(sourceUrl).hostname
      : attribution?.split(",")[0].trim() || null;
    const metadata: Metadata = markSample(input.metadata, input.sample);
    metadata.quoteText = body;
    if (attribution) metadata.attribution = attribution;
    if (sourceUrl) metadata.sourceUrl = sourceUrl;
    metadata.text = attribution ? `${body}\n\n${attribution}` : body;
    const fingerprint = quoteContentFingerprint(body, sourceUrl);
    const id = randomUUID();
    const now = Date.now();
    return yield* sql.withTransaction(
      Effect.gen(function* () {
        const repeated = yield* repeatedTextCapture(fingerprint, now, input.sample === true);
        if (repeated) return repeated;
        yield* sql`INSERT INTO items (id, kind, title, description, body, body_format, source_url,
          source_label, metadata, ocr_text, content_fingerprint, created_at, updated_at)
          VALUES (${id}, 'quote', ${body}, ${attribution}, '', '', ${sourceUrl}, ${sourceLabel},
          ${JSON.stringify(metadata)}, '', ${fingerprint}, ${now}, ${now})`;
        yield* jobs.enqueue(id, "generate_embedding");
        return createdCapture(yield* writtenItem(ctx, id));
      }),
    );
  });

  // The lookup and the insert share a transaction, and the client runs one at a time,
  // so two captures of one page at once still make one item.
  const captureUrl = Effect.fnUntraced(function* (input: CaptureUrlInput) {
    const sourceUrl = yield* normalizeHttpUrl(input.sourceUrl);
    const sourceLabel = new URL(sourceUrl).hostname;
    const title = nonEmpty(input.title) ?? sourceLabel;
    const metadata = {
      captureSource: input.captureSource ?? "",
      pendingUrlCapture: { initialTitle: title, preserveTitle: Boolean(nonEmpty(input.title)) },
      sourceUrl,
      text: "",
      imageUrls: [],
      imageDimensions: [],
      safeEmbeds: [],
      html: "",
    };
    const urlKey = pageUrlKey("url", sourceUrl);
    const id = randomUUID();
    const now = Date.now();
    return yield* sql.withTransaction(
      Effect.gen(function* () {
        const [found] = yield* sql<{ id: string }>`SELECT id FROM items
          WHERE url_key = ${urlKey} ORDER BY archived, created_at LIMIT 1`;
        if (found) {
          const restored = yield* sql`UPDATE items SET archived = 0, updated_at = ${now}
            WHERE id = ${found.id} AND archived = 1`.raw;
          const item = yield* writtenItem(ctx, found.id);
          return changes(restored) > 0 ? restoredCapture(item) : existingCapture(item);
        }
        yield* sql`INSERT INTO items (id, kind, title, description, body, body_format, source_url,
          source_label, metadata, ocr_text, url_key, created_at, updated_at)
          VALUES (${id}, 'url', ${title}, NULL, '', '', ${sourceUrl}, ${sourceLabel},
          ${JSON.stringify(metadata)}, '', ${urlKey}, ${now}, ${now})`;
        yield* jobs.enqueue(id, URL_ENRICHMENT_JOB);
        return createdCapture(yield* writtenItem(ctx, id));
      }),
    );
  });

  const updateItem = Effect.fnUntraced(function* (input: UpdateItemInput) {
    if (input.body != null && !input.body.trim())
      return yield* invalidInput("body cannot be empty");
    let metadata: Metadata | undefined;
    let body: string | null = null;
    let textFingerprint: string | null = null;
    const needsCurrent =
      input.metadata != null ||
      input.metadataPatch != null ||
      input.body != null ||
      input.sourceUrl != null ||
      input.note != null;
    const current = needsCurrent ? yield* getItem(input.id) : null;
    if (needsCurrent && !current) return yield* itemNotFound(input.id);
    // A note's words are its body; a second, unseen note on it would still be found by search.
    if (input.note != null && current?.kind === "note")
      return yield* invalidInput("a note keeps its words in its body");
    // Only capture marks a sample, so a metadata write keeps the mark as it was.
    if (current && (input.metadata != null || input.metadataPatch != null))
      metadata = markSample(
        input.metadata ?? { ...current.metadata, ...input.metadataPatch },
        current.metadata.sample === true,
      );
    if (input.body != null) {
      // A note's identity is its exact markdown. Other editable bodies keep their legacy trim.
      body = current?.kind === "note" ? input.body : input.body.trim();
      if (current?.kind === "note") textFingerprint = noteContentFingerprint(body);
    }
    const sourceUrl = input.sourceUrl == null ? null : yield* normalizeHttpUrl(input.sourceUrl);
    if (current?.kind === "quote" && sourceUrl != null) {
      const metadataForIdentity = metadata ?? current.metadata;
      const quoteText =
        typeof metadataForIdentity.quoteText === "string"
          ? metadataForIdentity.quoteText
          : (current.title ?? current.body);
      textFingerprint = quoteContentFingerprint(quoteText.trim(), sourceUrl);
    }
    let bodyFormat = body == null ? null : "md";
    if (input.bodyFormat != null) {
      const requested = input.bodyFormat.trim().toLowerCase();
      if (requested && requested !== "md") return yield* invalidInput("bodyFormat must be 'md'");
      bodyFormat = "md";
    }
    const description =
      input.description == null
        ? body == null
          ? null
          : markdownToPlainText(body)
        : input.description.trim();
    const updated = yield* sql`UPDATE items SET
      title = COALESCE(${input.title == null ? null : input.title.trim()}, title),
      description = COALESCE(${description}, description), body = COALESCE(${body}, body),
      body_format = COALESCE(${bodyFormat}, body_format),
      note = COALESCE(${input.note ?? null}, note),
      source_url = COALESCE(${sourceUrl}, source_url),
      source_label = COALESCE(${input.sourceLabel ?? null}, source_label),
      local_asset_path = COALESCE(${input.localAssetPath ?? null}, local_asset_path),
      thumbnail_path = COALESCE(${input.thumbnailPath ?? null}, thumbnail_path),
      metadata = COALESCE(${metadata == null ? null : JSON.stringify(metadata)}, metadata),
      content_fingerprint = COALESCE(${textFingerprint}, content_fingerprint),
      updated_at = ${Date.now()} WHERE id = ${input.id}`.raw;
    if (!changes(updated)) return yield* itemNotFound(input.id);
    if (input.title != null || input.description != null || input.body != null)
      yield* adopt(input.id);
    const shouldReembed = (
      [
        "title",
        "description",
        "body",
        "bodyFormat",
        "note",
        "metadata",
        "metadataPatch",
        "localAssetPath",
      ] as const
    ).some((key) => input[key] != null);
    if (shouldReembed) yield* jobs.enqueue(input.id, "generate_embedding");
    return yield* writtenItem(ctx, input.id);
  });

  const archiveItem = Effect.fnUntraced(function* (id: string, archived = true) {
    const updated = yield* sql`UPDATE items SET archived = ${Number(archived)},
      updated_at = ${Date.now()} WHERE id = ${id}`.raw;
    if (!changes(updated)) return yield* itemNotFound(id);
    return yield* writtenItem(ctx, id);
  });

  // One statement, so all of them move or none do. Unknown ids and items already in that state
  // are skipped: the answer is the cards it moved, which is what an undo moves back.
  const archiveItems = Effect.fnUntraced(function* (ids: ReadonlyArray<string>, archived: boolean) {
    if (ids.length === 0) return [];
    const moved = yield* sql<{ id: string }>`UPDATE items SET archived = ${Number(archived)},
      updated_at = ${Date.now()}
      WHERE id IN (SELECT value FROM json_each(${JSON.stringify(ids)}))
        AND archived <> ${Number(archived)}
      RETURNING id`;
    return yield* getItemCards(moved.map((row) => row.id));
  });

  // Deleting is only for what the user archived and for samples.
  const deletable = (only: "archived" | "sample") =>
    only === "archived" ? sql`archived = 1` : isSample;

  // `only` is checked again as the row is deleted, so an item that changed since it was listed stays.
  const removeItem = Effect.fnUntraced(function* (id: string, only: "archived" | "sample") {
    const which = deletable(only);
    const [row] = yield* sql`SELECT id FROM items WHERE id = ${id} AND ${which}`;
    if (!row) return yield* itemNotFound(id);
    const assetDirectory = join(ctx.assetsDirectory, id);
    let pendingRemoval: string | undefined;
    if (isSafeItemId(id)) {
      const target = `${assetDirectory}.delete-${randomUUID()}`;
      pendingRemoval = yield* attempt(() => rename(assetDirectory, target)).pipe(
        Effect.as<string | undefined>(target),
        Effect.catchIf(isMissing, () => Effect.succeed(undefined)),
      );
    }
    const removal = pendingRemoval;
    yield* sql
      .withTransaction(
        Effect.gen(function* () {
          const deleted = yield* sql`DELETE FROM items WHERE id = ${id} AND ${which}`.raw;
          if (!changes(deleted)) return yield* itemNotFound(id);
          yield* sql`DELETE FROM space_items WHERE item_id = ${id}`;
          yield* sql`DELETE FROM space_exclusions WHERE item_id = ${id}`;
          yield* sql`DELETE FROM item_image_fingerprints WHERE item_id = ${id}`;
        }),
      )
      .pipe(
        Effect.tapError(() =>
          removal
            ? attempt(() => rename(removal, assetDirectory)).pipe(Effect.ignore)
            : Effect.void,
        ),
      );
    if (removal) yield* attempt(() => rm(removal, { recursive: true, force: true }));
  });

  const deleteItem = (id: string) => removeItem(id, "archived");

  // An item that fails, or changed after the list was read, is kept.
  const removeAll = Effect.fnUntraced(function* (only: "archived" | "sample") {
    const rows = yield* sql<{ id: string }>`SELECT id FROM items WHERE ${deletable(only)}`;
    const deleted: string[] = [];
    for (const { id } of rows) {
      const exit = yield* Effect.exit(removeItem(id, only));
      if (exit._tag === "Success") deleted.push(id);
    }
    return deleted;
  });

  const sampleCount = () =>
    sql<{ n: number }>`SELECT COUNT(*) AS n FROM items WHERE ${isSample}`.pipe(
      Effect.map(([row]) => row?.n ?? 0),
    );

  type Narrowing = {
    kind?: (typeof ITEM_KINDS)[number];
    ids?: ReadonlyArray<string> | null;
    since?: number;
    until?: number;
  };

  // The kind a card shows is not a column, so it is sorted out here, from light rows.
  const narrowed = Effect.fnUntraced(function* (
    { kind, ids, since, until }: Narrowing,
    after: typeof BrowseCursor.Type | null,
    limit?: number,
  ) {
    const rows = yield* sql<{
      id: string;
      kind: string;
      source_url: string | null;
      is_post: number;
      created_at: number;
    }>`SELECT id, kind,
      CASE WHEN lower(kind) IN ('article', 'url') THEN source_url END AS source_url,
      ${sql.literal(isXPostSql)} AS is_post, created_at
      FROM items WHERE ${sql.and([
        sql`archived = 0`,
        ids ? sql`id IN (SELECT value FROM json_each(${JSON.stringify(ids)}))` : sql.literal("1"),
        since == null ? sql.literal("1") : sql`created_at >= ${since}`,
        until == null ? sql.literal("1") : sql`created_at <= ${until}`,
        after ? sql`(created_at, id) < (${after[0]}, ${after[1]})` : sql.literal("1"),
      ])} ORDER BY created_at DESC, id DESC
      ${limit && !kind ? sql`LIMIT ${limit}` : sql.literal("")}`;
    return kind
      ? rows.filter((row) => itemKind(row.kind, row.source_url, row.is_post === 1) === kind)
      : rows;
  });

  /** The ids of the unarchived items of one card kind and save time, among `ids` when given. */
  const narrowIds = (narrowing: Narrowing) =>
    Effect.map(narrowed(narrowing, null), (rows) => rows.map((row) => row.id));

  /** One page of those, newest saved first. Only the page's cards are read whole. */
  const browseCards = Effect.fnUntraced(function* ({
    cursor,
    limit,
    ...narrowing
  }: Narrowing & { cursor?: string | null; limit: number }) {
    const after = yield* readCursor(decodeBrowseCursor, cursor ?? null);
    // One more than the page tells whether another follows.
    const matching = yield* narrowed(narrowing, after, limit + 1);
    const page = matching.slice(0, limit);
    const last = page.at(-1);
    const cards = new Map(
      (yield* getItemCards(page.map((row) => row.id))).map((card) => [card.id, card]),
    );
    return {
      cards: page.flatMap((row) => cards.get(row.id) ?? []),
      next:
        matching.length > limit && last
          ? Buffer.from(
              JSON.stringify([last.created_at, last.id] satisfies typeof BrowseCursor.Type),
            ).toString("base64url")
          : null,
    };
  });

  // Only articles can turn out to be video links, so only they keep their URL in the grouping.
  const kindCounts = Effect.fnUntraced(function* () {
    const rows = yield* sql<{
      kind: string;
      source_url: string | null;
      is_post: number;
      n: number;
    }>`
      SELECT kind,
        CASE WHEN lower(kind) IN ('article', 'url') THEN source_url END AS source_url,
        ${sql.literal(isXPostSql)} AS is_post,
        COUNT(*) AS n
      FROM items WHERE archived = 0 GROUP BY 1, 2, 3`;
    const totals = new Map<(typeof ITEM_KINDS)[number], number>();
    for (const row of rows) {
      const kind = itemKind(row.kind, row.source_url, row.is_post === 1);
      totals.set(kind, (totals.get(kind) ?? 0) + row.n);
    }
    return ITEM_KINDS.flatMap((kind) => {
      const count = totals.get(kind);
      return count ? [{ kind, count }] : [];
    }).sort((a, b) => b.count - a.count);
  });

  return {
    kindCounts,
    browseCards,
    narrowIds,
    listActiveItems: () => selectCards(ctx, sql`archived = 0`),
    listArchivedItems: () => selectCards(ctx, sql`archived = 1`),
    cardsPage: (archived: boolean, cursor: string | null, limit: number) =>
      pageCards(ctx, sql`archived = ${archived ? 1 : 0}`, cursor, limit),
    getItemCards,
    getItem,
    getItemContent: Effect.fnUntraced(function* (id: string) {
      const [row] = yield* sql<{ id: string; body: string; body_format: string }>`SELECT id, body,
        body_format FROM items WHERE id = ${id}`;
      if (!row) return yield* itemNotFound(id);
      return { id: row.id, body: row.body, bodyFormat: row.body_format };
    }),
    createNote,
    createQuote,
    captureUrl,
    updateItem,
    archiveItem,
    archiveItems,
    deleteItem,
    deleteArchived: () => removeAll("archived"),
    // Archived samples go too. Nothing the user saved, or wrote in, is a sample.
    removeSamples: () => removeAll("sample"),
    sampleCount,
  };
}
