import { randomUUID } from "node:crypto";
import { Effect } from "effect";
import type { ImportLinksInput } from "@inkling/contracts";
import { normalizeHttpUrl } from "@inkling/ingestion/url";
import type { StorageContext } from "./context.ts";
import { URL_ENRICHMENT_JOB } from "./jobs.ts";
import { nonEmpty, pageUrlKey } from "./shared.ts";

// Small enough that a capture made during a long import waits for one batch, not the import.
const BATCH = 250;
const MAX_LABELS = 30;

type Prepared = {
  key: string;
  sourceUrl: string;
  title: string | null;
  savedAt: number | null;
  labels: string[];
  note: string | null;
};

const chunks = <T>(values: readonly T[], size: number) =>
  Array.from({ length: Math.ceil(values.length / size) }, (_, i) =>
    values.slice(i * size, (i + 1) * size),
  );

/**
 * Links from another app become link items at once, as a capture does, and their pages are
 * read by the ordinary enrichment jobs, through the same lanes as every other capture. The
 * import never waits on the network.
 */
export function makeLinkImport(
  ctx: StorageContext,
  deleteItem: (id: string) => Effect.Effect<void, unknown>,
) {
  const { sql, jobs } = ctx;

  const heldKeys = (keys: readonly string[]) =>
    sql<{ url_key: string }>`SELECT url_key FROM items
      WHERE url_key IN (SELECT value FROM json_each(${JSON.stringify(keys)}))`.pipe(
      Effect.map((rows) => new Set(rows.map((row) => row.url_key))),
    );

  const importLinks = Effect.fnUntraced(function* (input: ImportLinksInput) {
    const now = Date.now();
    const from = nonEmpty(input.from)?.slice(0, 60) ?? "another app";
    let rejected = 0;
    let existing = 0;
    const byKey = new Map<string, Prepared>();
    for (const link of input.links) {
      const sourceUrl = normalizeHttpUrl(link.url);
      const key = sourceUrl && pageUrlKey("url", sourceUrl);
      if (!sourceUrl || !key) {
        rejected++;
        continue;
      }
      if (byKey.has(key)) {
        existing++;
        continue;
      }
      const savedAt =
        typeof link.savedAt === "number" &&
        Number.isFinite(link.savedAt) &&
        link.savedAt > 0 &&
        link.savedAt <= now
          ? Math.trunc(link.savedAt)
          : null;
      byKey.set(key, {
        key,
        sourceUrl,
        title: nonEmpty(link.title)?.slice(0, 1_000) ?? null,
        savedAt,
        labels: (link.labels ?? []).flatMap((label) => nonEmpty(label) ?? []).slice(0, MAX_LABELS),
        note: nonEmpty(link.note)?.slice(0, 10_000) ?? null,
      });
    }

    const batches = chunks([...byKey.values()], BATCH);
    if (input.dryRun) {
      let added = 0;
      for (const links of batches) {
        const held = yield* heldKeys(links.map((link) => link.key));
        existing += held.size;
        added += links.length - held.size;
      }
      return { batch: null, added, existing, rejected };
    }

    const batch = randomUUID();
    let added = 0;
    for (const links of batches) {
      // Each batch looks again, so a page captured while the import runs is not saved twice.
      added += yield* sql.withTransaction(
        Effect.gen(function* () {
          const held = yield* heldKeys(links.map((link) => link.key));
          existing += held.size;
          let inserted = 0;
          for (const link of links) {
            if (held.has(link.key)) continue;
            const id = randomUUID();
            const sourceLabel = new URL(link.sourceUrl).hostname;
            const title = link.title ?? sourceLabel;
            const metadata = {
              captureSource: "import",
              // A title from the other app is the user's, and stays; a missing one is filled in.
              pendingUrlCapture: { initialTitle: title, preserveTitle: link.title !== null },
              sourceUrl: link.sourceUrl,
              text: "",
              imageUrls: [],
              imageDimensions: [],
              safeEmbeds: [],
              html: "",
              imported: {
                from,
                batch,
                ...(link.labels.length > 0 ? { labels: link.labels } : {}),
                ...(link.note ? { note: link.note } : {}),
              },
            };
            // Saved when the user saved it there; it arrives now, so the import shows at the top.
            yield* sql`INSERT INTO items (id, kind, title, description, body, body_format,
              source_url, source_label, metadata, ocr_text, url_key, created_at, updated_at)
              VALUES (${id}, 'url', ${title}, NULL, '', '', ${link.sourceUrl}, ${sourceLabel},
              ${JSON.stringify(metadata)}, '', ${link.key}, ${link.savedAt ?? now}, ${now})`;
            yield* jobs.enqueue(id, URL_ENRICHMENT_JOB);
            inserted++;
          }
          return inserted;
        }),
      );
    }
    return { batch: added > 0 ? batch : null, added, existing, rejected };
  });

  // Each item goes through the archive and out as a delete would; one that fails stays archived.
  const undoLinkImport = Effect.fnUntraced(function* (batch: string) {
    const rows = yield* sql<{ id: string }>`SELECT id FROM items
      WHERE json_valid(metadata) AND json_extract(metadata, '$.imported.batch') = ${batch}`;
    const ids = rows.map((row) => row.id);
    if (ids.length === 0) return [];
    yield* sql`UPDATE items SET archived = 1, updated_at = ${Date.now()}
      WHERE id IN (SELECT value FROM json_each(${JSON.stringify(ids)}))`;
    const deleted: string[] = [];
    for (const id of ids) {
      const exit = yield* Effect.exit(deleteItem(id));
      if (exit._tag === "Success") deleted.push(id);
    }
    return deleted;
  });

  return { importLinks, undoLinkImport };
}
