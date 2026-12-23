import { Effect, Predicate } from "effect";
import { SqlClient } from "effect/sql";
import { IMAGE_MODEL } from "@inkling/contracts/jobs";
import type { ItemDetail } from "@inkling/contracts";
import { markdownToPlainText } from "@inkling/ingestion/markdown-text";
import { JobQueue } from "../storage/jobs.ts";
import { Library } from "../storage/library.ts";
import type { Processor } from "../storage/worker.ts";
import { assetPath, reportProgress, requireItem } from "./job-items.ts";
import { JobsWorker, workerClient } from "./worker-client.ts";

export function embeddingText(
  item: Pick<
    ItemDetail,
    "title" | "description" | "body" | "bodyFormat" | "note" | "ocrText" | "metadata"
  >,
) {
  const bodyValue = item.body.trim();
  const body = bodyValue
    ? item.bodyFormat === "md"
      ? markdownToPlainText(bodyValue)
      : bodyValue
    : null;
  const parts = [item.title, item.note, body ?? item.description, item.ocrText]
    .map((value) => value?.trim())
    .filter(Boolean);

  if (body == null) {
    for (const key of ["text", "extractedText"]) {
      if (key === "extractedText" && item.metadata.extractedText === item.metadata.text) continue;
      const value = String(item.metadata[key] ?? "").trim();
      if (value) parts.push(value);
    }
  }

  // An imported link's tags, folder and note from the other app.
  const imported = item.metadata.imported;
  if (Predicate.isObject(imported)) {
    for (const [key, separator] of [
      ["tags", ", "],
      ["folder", " / "],
    ] as const) {
      const values = imported[key];
      const text = Array.isArray(values)
        ? values.filter((value) => typeof value === "string").join(separator)
        : "";
      if (text) parts.push(text);
    }
    if (typeof imported.note === "string" && imported.note.trim()) parts.push(imported.note.trim());
  }

  return parts.length ? parts.join("\n\n") : null;
}

export const enqueueStaleImageEmbeddings = Effect.gen(function* () {
  const sql = yield* SqlClient.SqlClient;
  const jobs = yield* JobQueue;
  const items = yield* sql<{ item_id: string }>`SELECT e.item_id FROM item_embeddings e
    JOIN items i ON i.id = e.item_id
    WHERE e.kind = 'image' AND e.model != ${IMAGE_MODEL} AND i.kind = 'image'`;
  yield* Effect.forEach(items, (item) => jobs.enqueue(item.item_id, "generate_embedding"), {
    discard: true,
  });
  return items.length;
});

// A token covers at least one character, so text shorter than this always fit the
// old single 8192-token window; longer text may have been cut off before windowing.
const mayHaveBeenCut = 8000;
const longTextBackfill = "long_text_embeddings_v1";

/** Once per library: re-embeds text that the old single window may have cut off. */
export const enqueueLongTextEmbeddings = Effect.gen(function* () {
  const sql = yield* SqlClient.SqlClient;
  const jobs = yield* JobQueue;
  const done = yield* sql`SELECT 1 FROM app_settings WHERE key = ${longTextBackfill}`;
  if (done.length > 0) return 0;
  const items = yield* sql<{ item_id: string }>`SELECT e.item_id FROM item_embeddings e
    JOIN items i ON i.id = e.item_id
    WHERE e.kind = 'text' AND i.archived = 0
      AND length(coalesce(i.title, '')) + length(coalesce(i.description, '')) + length(i.body)
        + length(i.ocr_text) + length(i.metadata) >= ${mayHaveBeenCut}`;
  yield* Effect.forEach(items, (item) => jobs.enqueue(item.item_id, "generate_embedding"), {
    discard: true,
  });
  yield* sql`INSERT OR REPLACE INTO app_settings (key, value) VALUES (${longTextBackfill}, '1')`;
  return items.length;
});

export const generateEmbedding: Processor<Library | JobQueue | JobsWorker> = Effect.fnUntraced(
  function* (job, workerId) {
    const library = yield* Library;
    const worker = yield* workerClient;
    const item = yield* requireItem(job.itemId);
    const text = embeddingText(item);
    // A new image is embedded before its OCR, then again once OCR adds text; its
    // pixels have not changed, so a current-model image vector is kept, not recomputed.
    const embedImage =
      item.kind === "image" && !(yield* library.hasImageEmbedding(item.id, IMAGE_MODEL));
    const total = Number(Boolean(text)) + Number(embedImage);
    yield* reportProgress(job, workerId, 0, total, "Loading local Nomic embedding models");
    let current = 0;

    if (text) {
      const { model, bytes, dimension } = yield* worker.embedText({ text });
      yield* library.storeEmbedding(item.id, "text", model, bytes, dimension);
      current += 1;
      yield* reportProgress(job, workerId, current, total, "Text search index ready");
    }

    if (embedImage) {
      const path = yield* assetPath(item.localAssetPath);
      const { model, bytes, dimension } = yield* worker.embedImage({ path });
      yield* library.storeEmbedding(item.id, "image", model, bytes, dimension);
      yield* reportProgress(job, workerId, current + 1, total, "Image similarity index ready");
    }
  },
);
