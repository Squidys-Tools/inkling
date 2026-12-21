import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { Effect, Predicate } from "effect";
import type { SqlClient } from "effect/sql";
import { urlKey } from "@inkling/ingestion/url";
import { invalidInput } from "./errors.ts";

export type Metadata = Record<string, unknown>;

/**
 * True for an item the welcome added as a sample. The partial index `idx_items_sample`
 * repeats this exact text, so a query that filters by it reads only the samples.
 */
export const isSampleSql =
  "(CASE WHEN json_valid(metadata) THEN json_extract(metadata, '$.sample') END) = 1";

/** `metadata` with the sample mark set as `sample` says, whatever `metadata` itself claims. */
export function markSample(metadata: Metadata | undefined, sample: boolean | undefined) {
  const { sample: _claimed, ...rest } = metadata ?? {};
  return sample ? { ...rest, sample: true } : rest;
}

/** A sample the user saves again, or writes in, is theirs from then on: removing samples keeps it. */
export const adoptSample = (sql: SqlClient.SqlClient, id: string) =>
  sql`UPDATE items SET metadata = json_remove(metadata, '$.sample')
    WHERE id = ${id} AND ${sql.literal(isSampleSql)}`;

export function parseJson<T>(text: string, fallback: T): T {
  try {
    return JSON.parse(text);
  } catch {
    return fallback;
  }
}

export function nonEmpty(value: unknown) {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : null;
}

export function isWebUrl(value: string): boolean {
  try {
    const { protocol } = new URL(value);
    return protocol === "http:" || protocol === "https:";
  } catch {
    return false;
  }
}

function normalizedHttpUrl(value: unknown) {
  let url: URL;
  try {
    url = new URL(String(value ?? "").trim());
  } catch {
    return null;
  }
  if (!(url.protocol === "http:" || url.protocol === "https:") || !url.hostname) return null;
  url.hash = "";
  return url.toString();
}

export const normalizeHttpUrl = Effect.fnUntraced(function* (value: unknown) {
  const normalized = normalizedHttpUrl(value);
  if (!normalized) {
    return yield* invalidInput("sourceUrl must use HTTP or HTTPS and include a host");
  }
  return normalized;
});

const sha256Text = (value: string) => createHash("sha256").update(value, "utf8").digest("hex");

export const noteContentFingerprint = (body: string) => sha256Text(JSON.stringify(["note", body]));

export const quoteContentFingerprint = (body: string, sourceUrl: string | null) =>
  sha256Text(JSON.stringify(["quote", body, sourceUrl]));

export const textCaptureFingerprint = (kind: string, body: string, sourceUrl: string | null) => {
  if (kind === "note") return noteContentFingerprint(body);
  if (kind !== "quote") return null;
  const normalized = sourceUrl ? normalizedHttpUrl(sourceUrl) : null;
  return sourceUrl && !normalized ? null : quoteContentFingerprint(body.trim(), normalized);
};

/** The key a page capture is found by again; notes and quotes only cite their URL. */
export const pageUrlKey = (kind: string, sourceUrl: string | null) =>
  sourceUrl && kind !== "note" && kind !== "quote" ? urlKey(sourceUrl) : null;

export const isSafeItemId = (id: string) => /^[a-zA-Z0-9_-]{1,128}$/.test(id);

export function clampLimit(limit: number, fallback: number, maximum: number) {
  return Number.isFinite(limit) ? Math.min(maximum, Math.max(1, Math.trunc(limit))) : fallback;
}

export async function sha256File(path: string) {
  const hash = createHash("sha256");
  for await (const chunk of createReadStream(path)) hash.update(chunk);
  return hash.digest("hex");
}

export const isMissing = (error: unknown) =>
  Predicate.hasProperty(error, "code") && error.code === "ENOENT";

// A statement run with `.raw` reports how many rows it touched.
export const changes = (result: unknown) => (result as { changes: number }).changes;
