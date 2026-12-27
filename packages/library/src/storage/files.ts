import { createHash, randomUUID } from "node:crypto";
import { mkdir, realpath, rm, writeFile } from "node:fs/promises";
import { extname, join, resolve } from "node:path";
import { Effect } from "effect";
import type { SaveFileInput } from "@inkling/contracts";
import { UnsupportedImageError } from "@inkling/contracts/jobs";
import {
  coarselyAlike,
  type ImageFingerprint,
  nearIdenticalImages,
} from "@inkling/ingestion/image-fingerprint";
import type { StorageContext } from "./context.ts";
import { createdCapture, existingCapture, restoredCapture } from "./capture-outcome.ts";
import { writtenItem } from "./rows.ts";
import { isInside } from "../paths.ts";
import { adoptSample, changes, nonEmpty } from "./shared.ts";
import { attempt, invalidInput, unsupportedImageInput } from "./errors.ts";
import { BOOK_COVER_JOB, IMAGE_THUMBNAIL_JOB, VIDEO_POSTER_JOB } from "./jobs.ts";
import { SCREENSHOT_SOURCE_LABEL, screenshotTitle } from "./screenshot-title.ts";

const maxFileBytes = 50 * 1024 * 1024;

const sanitizeFileName = Effect.fnUntraced(function* (value: string) {
  let name = Array.from(value.trim(), (character) =>
    /[\\/:*?"<>|]/.test(character) || /\p{Cc}/u.test(character) ? "_" : character,
  ).join("");
  while (name.endsWith(".") || name.endsWith(" ")) name = name.slice(0, -1);
  if (!name || name === "." || name === "..") {
    return yield* invalidInput("fileName must contain a usable file name");
  }
  const characters = Array.from(name).slice(0, 128);
  // Linux and macOS allow a name 255 bytes, and a character can take four.
  while (Buffer.byteLength(characters.join("")) > 250) characters.pop();
  name = characters.join("");
  if (name.startsWith(".")) name = `_${name}`;
  const stem = name.split(".")[0].toUpperCase();
  if (/^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/.test(stem)) name = `_${name}`;
  return name;
});

const normalizeFileKind = Effect.fnUntraced(function* (
  kind: string | null | undefined,
  mimeType: string | null,
  fileName: string,
) {
  const requested = nonEmpty(kind)?.toLowerCase();
  if (requested) {
    if (["image", "pdf", "video", "book"].includes(requested)) return requested;
    if (requested === "file" || requested === "other") return "file";
    return yield* invalidInput("kind must be image, pdf, video, book, or file");
  }
  const extension = extname(fileName).slice(1).toLowerCase();
  if (
    mimeType?.startsWith("image/") ||
    ["avif", "bmp", "gif", "ico", "jpeg", "jpg", "png", "tif", "tiff", "webp"].includes(extension)
  )
    return "image";
  if (mimeType === "application/pdf" || extension === "pdf") return "pdf";
  if (mimeType === "application/epub+zip" || extension === "epub") return "book";
  if (
    mimeType?.startsWith("video/") ||
    ["avi", "m4v", "mkv", "mov", "mp4", "mpeg", "webm", "wmv"].includes(extension)
  )
    return "video";
  return "file";
});

export function makeFiles(ctx: StorageContext) {
  const { sql, jobs } = ctx;

  // The image the library already has that `image` repeats, archived or not.
  const nearIdenticalImage = Effect.fnUntraced(function* (image: ImageFingerprint) {
    const candidates = (yield* sql<{ item_id: string; coarse: Uint8Array }>`SELECT f.item_id,
      f.coarse FROM item_image_fingerprints f JOIN items i ON i.id = f.item_id
      ORDER BY i.archived, i.created_at`).filter((row) => coarselyAlike(image.coarse, row.coarse));
    for (const { item_id, coarse } of candidates) {
      const [row] = yield* sql<{ fingerprint: Uint8Array }>`SELECT fingerprint
        FROM item_image_fingerprints WHERE item_id = ${item_id}`;
      if (row && nearIdenticalImages(image, { coarse, fingerprint: row.fingerprint }))
        return item_id;
    }
    return null;
  });

  const saveFile = Effect.fnUntraced(function* (input: SaveFileInput) {
    const fileName = yield* sanitizeFileName(input.fileName);
    const id = randomUUID();
    const mimeType = nonEmpty(input.mimeType)?.toLowerCase() ?? null;
    const kind = yield* normalizeFileKind(input.kind, mimeType, fileName);
    // A view's window is the file, not its whole backing buffer (pooled Buffers share one).
    const bytes = Buffer.from(input.bytes.buffer, input.bytes.byteOffset, input.bytes.byteLength);
    if (bytes.length > maxFileBytes)
      return yield* invalidInput("file exceeds the 50 MB input limit");
    if (bytes.length === 0) return yield* invalidInput("file bytes cannot be empty");
    const contentHash = createHash("sha256").update(bytes).digest("hex");
    // A header read refuses a non-image and gives the card its shape. The fingerprint is the one
    // decode capture waits for; thumbnails and everything else are the jobs' work.
    const { inspectImage, fingerprintImage } = ctx.media;
    const { size, fingerprint } = yield* Effect.all(
      {
        size:
          kind === "image" && inspectImage
            ? attempt(() => inspectImage(bytes)).pipe(
                Effect.mapError((cause) =>
                  cause instanceof UnsupportedImageError ? unsupportedImageInput(cause) : cause,
                ),
              )
            : Effect.succeed(null),
        fingerprint:
          kind === "image" && fingerprintImage
            ? attempt(() => fingerprintImage(bytes)).pipe(Effect.orElseSucceed(() => null))
            : Effect.succeed(null),
      },
      { concurrency: "unbounded" },
    );
    const itemDirectory = join(ctx.assetsDirectory, id);
    yield* attempt(() => mkdir(itemDirectory, { recursive: true }));
    yield* attempt(() => writeFile(join(itemDirectory, fileName), bytes));
    const metadata = JSON.stringify({
      fileName,
      mimeType,
      byteLength: bytes.length,
      ...(size ? { mediaWidth: size.width, mediaHeight: size.height } : {}),
      ...(input.sample ? { sample: true } : {}),
    });
    const assetPath = `assets/items/${id}/${fileName}`;
    const now = Date.now();
    // One transaction looks and inserts, so two captures of one image at once make one item.
    const outcome = yield* sql.withTransaction(
      Effect.gen(function* () {
        const [same] = yield* sql<{ id: string }>`SELECT id FROM items
          WHERE content_hash = ${contentHash} ORDER BY archived, created_at LIMIT 1`;
        const found = same?.id ?? (fingerprint ? yield* nearIdenticalImage(fingerprint) : null);
        if (found) {
          if (!input.sample) yield* adoptSample(sql, found);
          const restored = yield* sql`UPDATE items SET archived = 0, updated_at = ${now}
            WHERE id = ${found} AND archived = 1`.raw;
          const item = yield* writtenItem(ctx, found);
          return changes(restored) > 0 ? restoredCapture(item) : existingCapture(item);
        }
        yield* sql`INSERT INTO items (id, kind, title, body, body_format, source_label,
          local_asset_path, metadata, ocr_text, content_hash, created_at, updated_at)
          VALUES (${id}, ${kind}, ${fileName}, '', 'md', ${mimeType}, ${assetPath}, ${metadata}, '',
          ${contentHash}, ${now}, ${now})`;
        if (fingerprint)
          yield* sql`INSERT INTO item_image_fingerprints (item_id, coarse, fingerprint)
            VALUES (${id}, ${fingerprint.coarse}, ${fingerprint.fingerprint})`;
        if (kind === "image") {
          // The palette job reads the thumbnail, so the thumbnail job queues it.
          yield* jobs.enqueue(id, IMAGE_THUMBNAIL_JOB);
          // The image vector takes a fraction of a second and OCR can take many, so the
          // photo is findable by what it shows first; OCR text re-queues the embedding.
          yield* jobs.enqueue(id, "generate_embedding");
          yield* jobs.enqueue(id, "ocr_image");
        }
        if (kind === "pdf") yield* jobs.enqueue(id, "ocr_pdf_page");
        // Queued ahead of the embedding so the card gets its poster before model loading.
        if (kind === "video") yield* jobs.enqueue(id, VIDEO_POSTER_JOB);
        if (kind === "book") yield* jobs.enqueue(id, BOOK_COVER_JOB);
        yield* jobs.enqueue(id, "generate_embedding");
        return createdCapture(yield* writtenItem(ctx, id));
      }),
    );
    if (outcome._tag !== "created")
      yield* attempt(() => rm(itemDirectory, { recursive: true, force: true }));
    return outcome;
  });

  const resolveAssetPath = Effect.fnUntraced(function* (assetPath: string) {
    const normalized = assetPath.replaceAll("\\", "/");
    if (!normalized.startsWith("assets/"))
      return yield* invalidInput("asset path must be relative to the managed assets directory");
    const parts = normalized.slice("assets/".length).split("/");
    if (parts.some((part) => !part || part === "." || part === ".." || part.includes(":"))) {
      return yield* invalidInput("asset path contains an unsafe segment");
    }
    const candidate = resolve(ctx.assetsRoot, ...parts);
    if (!isInside(candidate, ctx.assetsRoot))
      return yield* invalidInput("asset path escaped the managed assets directory");
    const realCandidate = yield* attempt(() => realpath(candidate));
    const root = yield* attempt(() => realpath(ctx.assetsRoot));
    if (!isInside(realCandidate, root))
      return yield* invalidInput("asset path escaped the managed assets directory");
    return realCandidate;
  });

  const saveScreenshotItem = Effect.fnUntraced(function* (input: SaveFileInput) {
    if (!input.bytes.length || input.bytes.length > maxFileBytes)
      return yield* invalidInput("screenshot exceeds the image input limit");
    const hash = createHash("sha256").update(input.bytes).digest("hex");
    return yield* sql.withTransaction(
      Effect.gen(function* () {
        const [imported] = yield* sql<{ id: string }>`SELECT id FROM items
        WHERE id = ${`screenshot-${hash}`}
        OR CASE WHEN json_valid(metadata) THEN json_extract(metadata, '$.screenshotHash') END = ${hash} LIMIT 1`;
        if (imported) return existingCapture(yield* writtenItem(ctx, imported.id));
        const outcome = yield* saveFile({ ...input, kind: "image" });
        if (outcome._tag !== "created") return outcome;
        yield* sql`UPDATE items SET metadata = json_set(metadata, '$.screenshotHash', ${hash}),
        title = ${screenshotTitle(outcome.title ?? input.fileName, outcome.createdAt)},
        source_label = ${SCREENSHOT_SOURCE_LABEL} WHERE id = ${outcome.id}`;
        return createdCapture(yield* writtenItem(ctx, outcome.id));
      }),
    );
  });
  const saveScreenshot = (input: SaveFileInput) =>
    saveScreenshotItem(input).pipe(Effect.map((saved) => saved._tag === "created"));
  return { saveFile, saveScreenshot, saveScreenshotItem, resolveAssetPath };
}
