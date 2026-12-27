import { createHash } from "node:crypto";
import { mkdir, mkdtemp, rename, rm, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import {
  imageExtension,
  missingXPostMedia,
  withXPostMediaPaths,
  X_MEDIA_SLOT,
} from "@inkling/ingestion/x-post-media";
import { articleLeadImage, localArticleImages } from "@inkling/ingestion/article-images";
import { COLOR_FAMILIES } from "@inkling/ingestion/colors";
import type { ImageColors } from "@inkling/contracts/jobs";
import { Effect, Predicate } from "effect";
import { isInside } from "../paths.ts";
import type { StorageContext, Thumbnail } from "./context.ts";
import { readItem, xPostOf } from "./rows.ts";
import { changes, isSafeItemId, nonEmpty, normalizeHttpUrl, parseJson } from "./shared.ts";
import { attempt, invalidInput, itemNotFound } from "./errors.ts";
import type { EpubBook } from "@inkling/contracts/jobs";
import {
  ARTICLE_IMAGES_JOB,
  BOOK_COVER_JOB,
  IMAGE_PALETTE_JOB,
  PDF_THUMBNAIL_JOB,
  URL_ENRICHMENT_JOB,
  VIDEO_POSTER_JOB,
  X_POST_MEDIA_JOB,
} from "./jobs.ts";

export type UrlArticle = {
  canonicalUrl?: unknown;
  title?: unknown;
  text?: unknown;
  description?: unknown;
  html?: unknown;
  author?: unknown;
  publishedDate?: unknown;
  extractor?: unknown;
  imageUrls?: unknown;
  imageDimensions?: unknown;
  safeEmbeds?: unknown;
  social?: unknown;
  book?: unknown;
};

type Candidate = { rowid: number; id: string };

/** Bytes of a saved page's pictures already in the library, which its total cap counts. */
export const articleImageBytes = (metadata: Record<string, unknown>) =>
  Predicate.isNumber(metadata.localImageBytes) ? metadata.localImageBytes : 0;

/** A downloaded picture for one of a saved post's slots, and the URL it came from. */
export type XPostMediaFile = { slot: string; url: string; bytes: Uint8Array };

/** A downloaded picture from a saved page, and the normalized URL its `<img>` names. */
export type ArticleImageFile = { url: string; bytes: Uint8Array };

const missingThumbnailCandidateSql = (kind: "pdf" | "video") => `SELECT rowid, id FROM items
  WHERE kind = '${kind}' AND rowid > ? AND thumbnail_path IS NULL AND local_asset_path != ''
  AND NOT EXISTS (SELECT 1 FROM jobs WHERE item_id = items.id AND kind = ? AND status = 'failed')
  ORDER BY rowid LIMIT 1`;

// Exported so a test can check the query plan walks the kind index without sorting.
export const pdfThumbnailCandidateSql = missingThumbnailCandidateSql("pdf");
const videoPosterCandidateSql = missingThumbnailCandidateSql("video");

const imagePaletteCandidateSql = `SELECT rowid, id FROM items
  WHERE kind = 'image' AND thumbnail_path IS NOT NULL AND rowid > ?
  AND NOT EXISTS (SELECT 1 FROM jobs WHERE item_id = items.id AND kind = ? AND status = 'failed')
  AND (json_type(metadata, '$.palette') IS NULL
    OR NOT EXISTS (SELECT 1 FROM item_colors WHERE item_id = items.id))
  ORDER BY rowid LIMIT 1`;

export function makeEnrichment(ctx: StorageContext) {
  const { sql, jobs } = ctx;
  const candidate = (query: string, afterRowid: number, kind: string) =>
    sql.unsafe<Candidate>(query, [afterRowid, kind]).pipe(Effect.map(([row]) => row));

  const storeOcrText = Effect.fnUntraced(function* (id: string, text: string, engine: string) {
    const [row] = yield* sql<{ metadata: string }>`SELECT metadata FROM items WHERE id = ${id}`;
    if (!row) return yield* itemNotFound(id);
    const parsed = parseJson<unknown>(row.metadata, {});
    const metadata = Predicate.isObject(parsed) ? parsed : {};
    delete metadata.ocrText;
    metadata.ocrEngine = engine;
    metadata.ocrCompletedAt = Date.now();
    // Leaves updated_at alone: the library sorts by it, and background OCR
    // finishing should not move a card the user did not touch.
    yield* sql`UPDATE items SET ocr_text = ${text}, metadata = ${JSON.stringify(metadata)}
      WHERE id = ${id}`;
  });

  const applyUrlEnrichment = Effect.fnUntraced(function* (
    jobId: string,
    workerId: string,
    article: UrlArticle,
  ) {
    const canonicalUrl = yield* normalizeHttpUrl(article.canonicalUrl ?? "");
    const articleTitle = nonEmpty(article.title);
    const text = nonEmpty(article.text) ?? "";
    const description = nonEmpty(article.description) ?? (text ? text.slice(0, 180) : null);
    const html = nonEmpty(article.html);
    const author = nonEmpty(article.author);
    const publishedDate = nonEmpty(article.publishedDate);
    const extractor = nonEmpty(article.extractor);
    const sourceLabel = new URL(canonicalUrl).hostname;

    return yield* sql.withTransaction(
      Effect.gen(function* () {
        const [job] = yield* sql<{ item_id: string }>`SELECT item_id FROM jobs WHERE id = ${jobId}
          AND kind = ${URL_ENRICHMENT_JOB} AND status = 'processing' AND worker_id = ${workerId}`;
        if (!job) return false;
        const item = yield* readItem(ctx, job.item_id);
        if (!item) return false;

        const metadata = { ...item.metadata };
        const pending = metadata.pendingUrlCapture;
        const shouldUseArticleTitle =
          Predicate.isObject(pending) &&
          pending.preserveTitle !== true &&
          item.title === pending.initialTitle;
        delete metadata.pendingUrlCapture;
        metadata.sourceUrl = canonicalUrl;
        if (text) {
          metadata.text = text;
          metadata.extractedText = text;
        }
        if (html) metadata.html = html;
        if (author) metadata.author = author;
        if (publishedDate) metadata.publishedDate = publishedDate;
        if (extractor) metadata.extractor = extractor;
        for (const key of ["imageUrls", "imageDimensions", "safeEmbeds"] as const) {
          const values = article[key];
          if (Array.isArray(values) && values.length > 0) metadata[key] = values;
        }
        if (article.social) metadata.social = article.social;
        const social = xPostOf(metadata);
        const book = Predicate.isObject(article.book) ? article.book : null;
        if (book) metadata.book = book;

        // A book page becomes a Book item; the stored kind is what cards, counts and Spaces read.
        // Leaves updated_at alone, as background OCR does: the library sorts by it, and pages
        // read one by one after an import would otherwise reshuffle the grid as each finishes.
        yield* sql`UPDATE items SET kind = ${book ? "book" : item.kind},
          title = ${shouldUseArticleTitle ? (articleTitle ?? item.title) : item.title},
          description = ${nonEmpty(item.description) ? item.description : description},
          source_url = ${canonicalUrl}, source_label = ${sourceLabel},
          metadata = ${JSON.stringify(metadata)}
          WHERE id = ${item.id}`;
        yield* jobs.enqueue(item.id, "generate_embedding");
        if (social && missingXPostMedia(social).length > 0)
          yield* jobs.enqueue(item.id, X_POST_MEDIA_JOB);
        if (
          !social &&
          !book &&
          (html || (Array.isArray(metadata.imageUrls) && metadata.imageUrls.length))
        )
          yield* jobs.enqueue(item.id, ARTICLE_IMAGES_JOB);
        if (book && !item.thumbnailPath) yield* jobs.enqueue(item.id, BOOK_COVER_JOB);
        return true;
      }),
    );
  });

  // Files land under fixed names in the item's own directory, so a retry overwrites its
  // earlier copy and deleting or exporting the item takes them along.
  const storeXPostMedia = Effect.fnUntraced(function* (
    id: string,
    files: ReadonlyArray<XPostMediaFile>,
  ) {
    const itemDirectory = resolve(ctx.assetsDirectory, id);
    if (!isSafeItemId(id) || !isInside(itemDirectory, resolve(ctx.assetsDirectory)))
      return yield* invalidInput("item id escaped the managed assets directory");
    const named = files.flatMap((file) => {
      const extension = imageExtension(file.bytes);
      return extension && X_MEDIA_SLOT.test(file.slot)
        ? [{ ...file, name: `x-${file.slot}.${extension}` }]
        : [];
    });
    if (named.length === 0) return false;
    const exists = sql`SELECT 1 FROM items WHERE id = ${id}`.pipe(
      Effect.map((rows) => rows.length > 0),
    );
    if (!(yield* exists)) return false;
    return yield* Effect.acquireUseRelease(
      attempt(() => mkdtemp(join(dirname(ctx.databasePath), ".inkling-x-media-"))),
      Effect.fnUntraced(function* (staging) {
        for (const file of named)
          yield* attempt(() => writeFile(join(staging, file.name), file.bytes));
        if (!(yield* exists)) return false;
        yield* attempt(() => mkdir(itemDirectory, { recursive: true }));
        for (const file of named)
          yield* attempt(() => rename(join(staging, file.name), join(itemDirectory, file.name)));
        const stored = new Map(
          named.map((file) => [
            file.slot,
            { url: file.url, path: `assets/items/${id}/${file.name}` },
          ]),
        );
        const updated = yield* sql.withTransaction(
          Effect.gen(function* () {
            const item = yield* readItem(ctx, id);
            const social = item && xPostOf(item.metadata);
            if (!social) return false;
            const next = withXPostMediaPaths(social, stored);
            yield* sql`UPDATE items SET metadata = json_set(metadata, '$.social', json(${JSON.stringify(next)}))
              WHERE id = ${id}`;
            return true;
          }),
        );
        // A permanent delete between the check and the rename leaves the files ownerless.
        if (!updated)
          yield* attempt(() =>
            Promise.all(named.map((file) => rm(join(itemDirectory, file.name), { force: true }))),
          );
        else yield* jobs.notify(id);
        return updated;
      }),
      (staging) => attempt(() => rm(staging, { recursive: true, force: true })).pipe(Effect.ignore),
    );
  });

  // Names come from a hash of the URL, never from the URL itself, so a retry overwrites its
  // earlier copy and no path a page chooses can step outside the item's directory.
  const storeArticleImages = Effect.fnUntraced(function* (
    id: string,
    files: ReadonlyArray<ArticleImageFile>,
  ) {
    const itemDirectory = resolve(ctx.assetsDirectory, id);
    if (!isSafeItemId(id) || !isInside(itemDirectory, resolve(ctx.assetsDirectory)))
      return yield* invalidInput("item id escaped the managed assets directory");
    const named = files.flatMap((file) => {
      const extension = imageExtension(file.bytes);
      const hash = createHash("sha256").update(file.url).digest("hex").slice(0, 32);
      return extension ? [{ ...file, name: `img-${hash}.${extension}` }] : [];
    });
    if (named.length === 0) return false;
    const exists = sql`SELECT 1 FROM items WHERE id = ${id}`.pipe(
      Effect.map((rows) => rows.length > 0),
    );
    if (!(yield* exists)) return false;
    return yield* Effect.acquireUseRelease(
      attempt(() => mkdtemp(join(dirname(ctx.databasePath), ".inkling-article-images-"))),
      Effect.fnUntraced(function* (staging) {
        for (const file of named)
          yield* attempt(() => writeFile(join(staging, file.name), file.bytes));
        if (!(yield* exists)) return false;
        yield* attempt(() => mkdir(itemDirectory, { recursive: true }));
        for (const file of named)
          yield* attempt(() => rename(join(staging, file.name), join(itemDirectory, file.name)));
        const updated = yield* sql.withTransaction(
          Effect.gen(function* () {
            const item = yield* readItem(ctx, id);
            if (!item) return false;
            const metadata = { ...item.metadata };
            const local = localArticleImages(metadata);
            let bytes = articleImageBytes(metadata);
            for (const file of named) {
              if (!local.has(file.url)) bytes += file.bytes.byteLength;
              local.set(file.url, `assets/items/${id}/${file.name}`);
            }
            metadata.localImages = Object.fromEntries(local);
            metadata.localImageBytes = bytes;
            const lead = articleLeadImage(metadata);
            const leadPath = lead && local.get(lead);
            if (leadPath) metadata.leadImagePath = leadPath;
            // Leaves updated_at alone, as background OCR does: the card did not change for the user.
            yield* sql`UPDATE items SET metadata = ${JSON.stringify(metadata)} WHERE id = ${id}`;
            return true;
          }),
        );
        // A permanent delete between the check and the rename leaves the files ownerless.
        if (!updated)
          yield* attempt(() =>
            Promise.all(named.map((file) => rm(join(itemDirectory, file.name), { force: true }))),
          );
        else yield* jobs.notify(id);
        return updated;
      }),
      (staging) => attempt(() => rm(staging, { recursive: true, force: true })).pipe(Effect.ignore),
    );
  });

  // Kinds whose thumbnail is rendered after capture, so the stored row may still
  // be waiting for one. An existing thumbnail is never replaced.
  const storeDerivedThumbnail = Effect.fnUntraced(function* (
    id: string,
    kind: string,
    thumbnail: Thumbnail,
    recordSize = false,
  ) {
    const pending = sql`SELECT 1 FROM items WHERE id = ${id} AND kind = ${kind}
      AND thumbnail_path IS NULL`.pipe(Effect.map((rows) => rows.length > 0));
    if (!(yield* pending)) return false;
    return yield* Effect.acquireUseRelease(
      attempt(() => mkdtemp(join(dirname(ctx.databasePath), ".inkling-thumbnail-"))),
      Effect.fnUntraced(function* (staging) {
        const staged = join(staging, "thumbnail.webp");
        yield* attempt(() => writeFile(staged, thumbnail.bytes));
        if (!(yield* pending)) return false;
        // A linked book has no asset directory until its cover arrives.
        yield* attempt(() => mkdir(join(ctx.assetsDirectory, id), { recursive: true }));
        yield* attempt(() => rename(staged, join(ctx.assetsDirectory, id, "thumbnail.webp")));
        const updated = yield* sql`UPDATE items SET
          thumbnail_path = ${`assets/items/${id}/thumbnail.webp`},
          metadata = CASE WHEN ${Number(recordSize)}
            THEN json_set(metadata, '$.mediaWidth', ${thumbnail.width ?? null},
              '$.mediaHeight', ${thumbnail.height ?? null})
            ELSE metadata END
          WHERE id = ${id} AND kind = ${kind} AND thumbnail_path IS NULL`.raw;
        if (changes(updated)) yield* jobs.notify(id);
        return changes(updated) > 0;
      }),
      (staging) => attempt(() => rm(staging, { recursive: true, force: true })).pipe(Effect.ignore),
    );
  });

  // The EPUB's own title replaces only the file name the item was saved under, never a title
  // the user typed; its author and summary fill only what is empty.
  const applyEpubBook = Effect.fnUntraced(function* (id: string, epub: Omit<EpubBook, "cover">) {
    return yield* sql.withTransaction(
      Effect.gen(function* () {
        const item = yield* readItem(ctx, id);
        if (item?.kind !== "book") return false;
        const metadata = { ...item.metadata };
        const title = epub.title && item.title === metadata.fileName ? epub.title : item.title;
        if (epub.author && !nonEmpty(metadata.author)) metadata.author = epub.author;
        const previous = Predicate.isObject(metadata.book) ? metadata.book : {};
        metadata.book = {
          coverUrls: [],
          ...previous,
          ...(epub.isbn ? { isbn: epub.isbn } : {}),
          ...(epub.pages ? { pages: epub.pages } : {}),
        };
        yield* sql`UPDATE items SET title = ${title},
          description = ${nonEmpty(item.description) ? item.description : nonEmpty(epub.description)},
          metadata = ${JSON.stringify(metadata)} WHERE id = ${id}`;
        yield* jobs.notify(id);
        return true;
      }),
    );
  });

  const storeImagePalette = Effect.fnUntraced(function* (
    id: string,
    { palette, colors }: ImageColors,
  ) {
    if (palette.length !== 5 || palette.some((color) => !/^#[0-9a-f]{6}$/i.test(color))) {
      return yield* invalidInput("image palette must contain five hex colors");
    }
    const families = new Set<string>(COLOR_FAMILIES);
    if (
      !colors.length ||
      colors.some(
        ({ family, coverage }) => !families.has(family) || !(coverage > 0 && coverage <= 1),
      )
    ) {
      return yield* invalidInput("image colors must name known families with coverage in (0, 1]");
    }
    const item = yield* readItem(ctx, id);
    if (item?.kind !== "image" && item?.kind !== "book") return false;
    const metadata = JSON.stringify({ ...item.metadata, palette });
    const updated = yield* sql.withTransaction(
      Effect.gen(function* () {
        const updated = yield* sql`UPDATE items SET metadata = ${metadata}
          WHERE id = ${id} AND kind = ${item.kind}`.raw;
        if (!changes(updated)) return updated;
        yield* sql`DELETE FROM item_colors WHERE item_id = ${id}`;
        for (const { family, coverage } of colors)
          yield* sql`INSERT INTO item_colors (item_id, family, coverage)
            VALUES (${id}, ${family}, ${coverage})`;
        return updated;
      }),
    );
    if (changes(updated)) yield* jobs.notify(id);
    return changes(updated) > 0;
  });

  return {
    storeOcrText,
    applyUrlEnrichment,
    hasImageEmbedding: (id: string, model: string) =>
      sql<{ found: number }>`SELECT 1 AS found FROM item_embeddings
        WHERE item_id = ${id} AND kind = 'image' AND model = ${model}`.pipe(
        Effect.map((rows) => rows.length > 0),
      ),
    nextPdfThumbnailCandidate: (afterRowid: number) =>
      candidate(pdfThumbnailCandidateSql, afterRowid, PDF_THUMBNAIL_JOB),
    nextVideoPosterCandidate: (afterRowid: number) =>
      candidate(videoPosterCandidateSql, afterRowid, VIDEO_POSTER_JOB),
    nextImagePaletteCandidate: (afterRowid: number) =>
      candidate(imagePaletteCandidateSql, afterRowid, IMAGE_PALETTE_JOB),
    storePdfThumbnail: (id: string, thumbnail: Thumbnail) =>
      storeDerivedThumbnail(id, "pdf", thumbnail),
    storeVideoPoster: (id: string, thumbnail: Thumbnail) =>
      storeDerivedThumbnail(id, "video", thumbnail),
    // The decoded size also lands in the metadata: BMP and ICO captures have no
    // header-only size, and an EXIF-rotated photo needs its oriented one.
    storeImageThumbnail: (id: string, thumbnail: Thumbnail) =>
      storeDerivedThumbnail(id, "image", thumbnail, true),
    storeBookCover: (id: string, thumbnail: Thumbnail) =>
      storeDerivedThumbnail(id, "book", thumbnail, true),
    applyEpubBook,
    storeImagePalette,
    storeXPostMedia,
    storeArticleImages,
  };
}
