import { randomUUID } from "node:crypto";
import { Context, Effect, PubSub } from "effect";
import { SqlClient } from "effect/sql";
import type { Fragment } from "effect/sql/Statement";
import type { Job } from "@inkling/contracts";
import { storageFailure } from "./errors.ts";
import { changes } from "./shared.ts";

export const JOB_LEASE_MILLIS = 5 * 60 * 1000;
export const PDF_THUMBNAIL_JOB = "pdf_thumbnail";
export const IMAGE_PALETTE_JOB = "image_palette";
export const IMAGE_THUMBNAIL_JOB = "image_thumbnail";
export const VIDEO_POSTER_JOB = "video_poster";
export const URL_ENRICHMENT_JOB = "enrich_url";
export const X_POST_MEDIA_JOB = "x_post_media";
export const ARTICLE_IMAGES_JOB = "article_images";
export const BOOK_COVER_JOB = "book_cover";
const SILENT_JOB_KINDS = new Set([
  BOOK_COVER_JOB,
  PDF_THUMBNAIL_JOB,
  IMAGE_PALETTE_JOB,
  IMAGE_THUMBNAIL_JOB,
  VIDEO_POSTER_JOB,
  X_POST_MEDIA_JOB,
  ARTICLE_IMAGES_JOB,
]);
const silentKindsSql = [...SILENT_JOB_KINDS].map((kind) => `'${kind}'`).join(", ");

type JobRow = {
  id: string;
  item_id: string;
  kind: string;
  status: string;
  retry_count: number;
  max_retries: number;
  error_message: string | null;
  created_at: number;
  started_at: number | null;
  completed_at: number | null;
  progress_current: number;
  progress_total: number | null;
  progress_message: string | null;
};

type JobOwner = { item_id: string; kind: string };

function jobFromRow(row: JobRow): Job {
  return {
    id: row.id,
    itemId: row.item_id,
    kind: row.kind as Job["kind"],
    status: row.status as Job["status"],
    retryCount: row.retry_count,
    maxRetries: row.max_retries,
    errorMessage: row.error_message,
    createdAt: row.created_at,
    startedAt: row.started_at,
    completedAt: row.completed_at,
    progressCurrent: row.progress_current,
    progressTotal: row.progress_total,
    progressMessage: row.progress_message,
  };
}

export type JobQueueOptions = {
  now?: () => number;
  onUpdated?: (itemId: string) => void;
  retryDelaysMillis?: ReadonlyArray<number>;
  // Servers whose startup always runs backfill lanes name how many, so an early
  // idle caller cannot finish before those lanes have even registered.
  requiredIdleScans?: number;
};

export const makeJobQueue = Effect.fnUntraced(function* ({
  now = Date.now,
  onUpdated = () => {},
  retryDelaysMillis = [10_000, 30_000, 90_000],
  requiredIdleScans = 0,
}: JobQueueOptions = {}) {
  const sql = yield* SqlClient.SqlClient;
  // Workers listen here for newly queued kinds, so capture never waits for a poll.
  const enqueued = yield* PubSub.unbounded<string>();
  // Idle waiting uses a revision committed in the same transaction as each queue
  // mutation; an idle backfill scan is current only after that persisted revision.
  const activity = yield* PubSub.unbounded<true>();
  const expectedIdleScans = new Set<string>();
  const finishedIdleScans = new Map<string, number>();
  const publishActivity = PubSub.publish(activity, true);
  const touchQueueRevision = sql`INSERT INTO app_settings (key, value) VALUES ('job_queue_revision', '1')
    ON CONFLICT(key) DO UPDATE SET value = CAST(app_settings.value AS INTEGER) + 1`;
  const idleSnapshot = () =>
    sql<{
      unfinished: number;
      revision: number;
    }>`SELECT
      (SELECT COUNT(*) FROM jobs WHERE status IN ('pending', 'processing')) AS unfinished,
      COALESCE((
        SELECT CAST(value AS INTEGER) FROM app_settings WHERE key = 'job_queue_revision'
      ), 0) AS revision`.pipe(Effect.map((rows) => rows[0]));

  const notify = (itemId: string) => Effect.sync(() => onUpdated(itemId));
  const announce = (job: JobOwner | undefined) =>
    job && !SILENT_JOB_KINDS.has(job.kind) ? notify(job.item_id) : Effect.void;
  const owned = (jobId: string, workerId: string) =>
    sql<JobOwner>`SELECT item_id, kind FROM jobs
      WHERE id = ${jobId} AND status = 'processing' AND worker_id = ${workerId}`.pipe(
      Effect.map((rows) => rows[0]),
    );

  // Inside a transaction the announcement waits for its commit, and a rollback drops it.
  const enqueue = Effect.fnUntraced(function* (itemId: string, kind: string) {
    const enqueuedJob = yield* sql.withTransaction(
      Effect.gen(function* () {
        const [existing] = yield* sql<{ id: string }>`SELECT id FROM jobs
          WHERE item_id = ${itemId} AND kind = ${kind} AND status IN ('pending', 'processing')
          ORDER BY CASE status WHEN 'pending' THEN 0 ELSE 1 END, created_at DESC LIMIT 1`;
        if (existing) return { id: existing.id, created: false };
        const id = randomUUID();
        yield* sql`INSERT INTO jobs (id, item_id, kind, status, created_at)
          VALUES (${id}, ${itemId}, ${kind}, 'pending', ${now()})`;
        yield* touchQueueRevision;
        return { id, created: true };
      }),
    );
    if (enqueuedJob.created) {
      yield* sql.afterCommit(
        Effect.gen(function* () {
          yield* announce({ item_id: itemId, kind });
          yield* PubSub.publish(enqueued, kind);
          yield* publishActivity;
        }),
      );
    }
    return enqueuedJob.id;
  });

  // Only each item's latest job per kind counts toward its status. The ids go in
  // as one JSON value so a large library cannot hit SQLite's parameter limit.
  const getForItems = (itemIds: ReadonlyArray<string>) =>
    itemIds.length === 0
      ? Effect.succeed([] as Job[])
      : sql<JobRow>`SELECT * FROM (
          SELECT *, ROW_NUMBER() OVER (PARTITION BY item_id, kind ORDER BY created_at DESC, rowid DESC) AS rank
          FROM jobs WHERE item_id IN (SELECT value FROM json_each(${JSON.stringify(itemIds)}))
          AND kind NOT IN (${sql.literal(silentKindsSql)})
        ) WHERE rank = 1 ORDER BY created_at DESC`.pipe(Effect.map((rows) => rows.map(jobFromRow)));

  const getForItem = (itemId: string) =>
    sql<JobRow>`SELECT * FROM jobs WHERE item_id = ${itemId}
      AND kind NOT IN (${sql.literal(silentKindsSql)}) ORDER BY created_at DESC, rowid DESC`.pipe(
      Effect.map((rows) => rows.map(jobFromRow)),
    );

  const countActive = () =>
    sql<{ count: number }>`SELECT COUNT(*) AS count FROM jobs
    WHERE status IN ('pending', 'processing') AND kind NOT IN (${sql.literal(silentKindsSql)})`.pipe(
      Effect.map((rows) => rows[0].count),
    );

  // Delayed retries are pending work too; terminal completed and failed rows are not.
  const countUnfinished = () =>
    sql<{ count: number }>`SELECT COUNT(*) AS count FROM jobs
    WHERE status IN ('pending', 'processing')`.pipe(Effect.map((rows) => rows[0].count));

  const enqueueOcr = Effect.fnUntraced(function* (itemId: string) {
    const [item] = yield* sql<{ kind: string }>`SELECT kind FROM items WHERE id = ${itemId}`;
    if (!item) return yield* storageFailure("item not found");
    const kind = item.kind === "image" ? "ocr_image" : item.kind === "pdf" ? "ocr_pdf_page" : null;
    if (!kind) return yield* storageFailure("OCR is only available for image and PDF items");
    return yield* enqueue(itemId, kind);
  });

  const claimNext = Effect.fnUntraced(function* (
    workerId: string,
    kinds: ReadonlyArray<string> | null = null,
    itemKinds: ReadonlyArray<string> | null = kinds,
  ) {
    if (kinds && kinds.length === 0) return null;
    const kindFilter = kinds ? sql`AND kind IN ${sql.in(kinds)}` : sql.literal("");
    const claimed = yield* sql.withTransaction(
      Effect.gen(function* () {
        // An item's jobs on one set of lanes run one at a time, in the order queued,
        // so its embedding still waits for its OCR text when several lanes claim.
        // Across items the most recently queued goes first: a fresh import is
        // indexed ahead of a backlog. Jobs queued in the same instant keep their order.
        const busyFilter = itemKinds ? sql`AND busy.kind IN ${sql.in(itemKinds)}` : sql.literal("");
        const earlierFilter = itemKinds
          ? sql`AND earlier.kind IN ${sql.in(itemKinds)}`
          : sql.literal("");
        // A pending job's lease_until is when its retry may start. An item's later jobs wait for it.
        const [row] = yield* sql<JobRow>`SELECT * FROM jobs WHERE status = 'pending' ${kindFilter}
          AND (lease_until IS NULL OR lease_until <= ${now()})
          AND NOT EXISTS (SELECT 1 FROM jobs busy WHERE busy.item_id = jobs.item_id
            AND busy.status = 'processing' ${busyFilter})
          AND NOT EXISTS (SELECT 1 FROM jobs earlier WHERE earlier.item_id = jobs.item_id
            AND earlier.status = 'pending' ${earlierFilter}
            AND (earlier.created_at, earlier.rowid) < (jobs.created_at, jobs.rowid))
          ORDER BY created_at DESC, rowid ASC LIMIT 1`;
        if (!row) return null;
        const startedAt = now();
        const updated = yield* sql`UPDATE jobs SET status = 'processing', started_at = ${startedAt},
          worker_id = ${workerId}, lease_until = ${startedAt + JOB_LEASE_MILLIS},
          progress_current = 0, progress_message = NULL
          WHERE id = ${row.id} AND status = 'pending'`.raw;
        return changes(updated) ? row : null;
      }),
    );
    if (!claimed) return null;
    yield* announce(claimed);
    const [row] = yield* sql<JobRow>`SELECT * FROM jobs WHERE id = ${claimed.id}`;
    return row ? jobFromRow(row) : null;
  });

  const renew = Effect.fnUntraced(function* (jobId: string, workerId: string) {
    const updated = yield* sql`UPDATE jobs SET lease_until = ${now() + JOB_LEASE_MILLIS}
      WHERE id = ${jobId} AND status = 'processing' AND worker_id = ${workerId}`.raw;
    if (!changes(updated)) return false;
    const [job] = yield* sql<JobOwner>`SELECT item_id, kind FROM jobs WHERE id = ${jobId}`;
    yield* announce(job);
    return true;
  });

  const complete = Effect.fnUntraced(function* (jobId: string, workerId: string) {
    const job = yield* owned(jobId, workerId);
    if (!job) return false;
    const completedAt = now();
    const updated = yield* sql.withTransaction(
      Effect.gen(function* () {
        const updated =
          yield* sql`UPDATE jobs SET status = 'completed', completed_at = ${completedAt},
          error_message = NULL, started_at = COALESCE(started_at, ${completedAt}), worker_id = NULL,
          lease_until = NULL, progress_current = COALESCE(progress_total, progress_current),
          progress_message = NULL
          WHERE id = ${jobId} AND status = 'processing' AND worker_id = ${workerId}`.raw;
        if (changes(updated)) yield* touchQueueRevision;
        return updated;
      }),
    );
    if (!changes(updated)) return false;
    yield* sql.afterCommit(
      Effect.gen(function* () {
        yield* announce(job);
        // Wakes idle lanes: the item's next job may have been waiting on this one.
        yield* PubSub.publish(enqueued, job.kind);
        yield* publishActivity;
      }),
    );
    return true;
  });

  const fail = Effect.fnUntraced(function* (
    jobId: string,
    workerId: string,
    error: string,
    { permanent = false }: { permanent?: boolean } = {},
  ) {
    const job = yield* owned(jobId, workerId);
    if (!job) return false;
    yield* sql.withTransaction(
      Effect.gen(function* () {
        const failedAt = now();
        const retrying = yield* sql`UPDATE jobs SET error_message = ${error},
          started_at = COALESCE(started_at, ${failedAt})
          WHERE id = ${jobId} AND status = 'processing' AND worker_id = ${workerId}
          AND retry_count < max_retries AND ${permanent ? 0 : 1}`.raw;
        if (changes(retrying)) {
          const [{ retry_count }] = yield* sql<{ retry_count: number }>`SELECT retry_count FROM jobs
            WHERE id = ${jobId}`;
          const delay = retryDelaysMillis[retry_count] ?? retryDelaysMillis.at(-1) ?? 0;
          yield* sql`UPDATE jobs SET status = 'pending', retry_count = retry_count + 1,
            worker_id = NULL, lease_until = ${failedAt + delay}, progress_current = 0,
            progress_message = NULL
            WHERE id = ${jobId} AND status = 'processing' AND worker_id = ${workerId}`;
        } else {
          yield* sql`UPDATE jobs SET status = 'failed', completed_at = ${failedAt},
            error_message = ${error}, progress_message = ${error}, worker_id = NULL,
            lease_until = NULL
            WHERE id = ${jobId} AND status = 'processing' AND worker_id = ${workerId}`;
        }
        yield* touchQueueRevision;
      }),
    );
    // A waiting retry needs no wake: the lanes' poll picks it up when its delay ends.
    yield* sql.afterCommit(
      Effect.gen(function* () {
        yield* announce(job);
        yield* publishActivity;
      }),
    );
    return true;
  });

  // Hands an interrupted job back untouched, so quitting mid-job costs no retry.
  const release = Effect.fnUntraced(function* (jobId: string, workerId: string) {
    const job = yield* owned(jobId, workerId);
    if (!job) return false;
    yield* sql.withTransaction(
      Effect.gen(function* () {
        yield* sql`UPDATE jobs SET status = 'pending', started_at = NULL, worker_id = NULL,
          lease_until = NULL, progress_current = 0, progress_message = NULL
          WHERE id = ${jobId} AND status = 'processing' AND worker_id = ${workerId}`;
        yield* touchQueueRevision;
      }),
    );
    yield* sql.afterCommit(
      Effect.gen(function* () {
        yield* announce(job);
        yield* PubSub.publish(enqueued, job.kind);
        yield* publishActivity;
      }),
    );
    return true;
  });

  const updateProgress = Effect.fnUntraced(function* (
    jobId: string,
    workerId: string,
    current: number,
    total: number | null = null,
    message: string | null = null,
  ) {
    const job = yield* owned(jobId, workerId);
    if (!job) return false;
    const progressCurrent = Math.max(0, current || 0);
    const progressTotal = total == null ? null : Math.max(progressCurrent, total || 0);
    const updated = yield* sql`UPDATE jobs SET progress_current = ${progressCurrent},
      progress_total = ${progressTotal}, progress_message = ${message}
      WHERE id = ${jobId} AND status = 'processing' AND worker_id = ${workerId}`.raw;
    if (!changes(updated)) return false;
    yield* announce(job);
    return true;
  });

  const retry = Effect.fnUntraced(function* (jobId: string) {
    const [job] = yield* sql<JobOwner>`SELECT item_id, kind FROM jobs
      WHERE id = ${jobId} AND status = 'failed'`;
    if (!job) return false;
    const updated = yield* sql.withTransaction(
      Effect.gen(function* () {
        // A failure that a newer job of its kind replaced stays failed: reviving it
        // would run the item's work twice, and the older run could land last.
        const updated = yield* sql`UPDATE jobs SET status = 'pending', error_message = NULL,
          started_at = NULL, completed_at = NULL, worker_id = NULL, lease_until = NULL,
          retry_count = 0, progress_current = 0, progress_message = NULL
          WHERE id = ${jobId} AND status = 'failed'
          AND NOT EXISTS (SELECT 1 FROM jobs newer WHERE newer.item_id = jobs.item_id
            AND newer.kind = jobs.kind
            AND (newer.created_at, newer.rowid) > (jobs.created_at, jobs.rowid))`.raw;
        if (changes(updated)) yield* touchQueueRevision;
        return updated;
      }),
    );
    if (!changes(updated)) return false;
    yield* sql.afterCommit(
      Effect.gen(function* () {
        yield* announce(job);
        yield* PubSub.publish(enqueued, job.kind);
        yield* publishActivity;
      }),
    );
    return true;
  });

  const requeue = Effect.fnUntraced(function* (condition: Fragment) {
    const rows = yield* sql.withTransaction(
      Effect.gen(function* () {
        const rows = yield* sql<JobOwner>`SELECT item_id, kind FROM jobs
          WHERE status = 'processing' AND ${condition}`;
        if (rows.length === 0) return rows;
        yield* sql`UPDATE jobs SET status = 'pending', started_at = NULL, error_message = NULL,
          worker_id = NULL, lease_until = NULL, progress_current = 0, progress_message = NULL
          WHERE status = 'processing' AND ${condition}`;
        yield* touchQueueRevision;
        return rows;
      }),
    );
    yield* sql.afterCommit(
      Effect.gen(function* () {
        yield* Effect.forEach(rows, announce, { discard: true });
        if (rows.length > 0) yield* publishActivity;
      }),
    );
    return rows.length;
  });

  // The app holds a single-instance lock, so at startup every processing job
  // belongs to a process that is gone and can be handed back right away.
  const recoverAfterExclusiveStartup = () => requeue(sql.literal("1 = 1"));

  const recoverExpired = () =>
    Effect.suspend(() => requeue(sql`(lease_until IS NULL OR lease_until <= ${now()})`));

  const expectIdleScan = Effect.fnUntraced(function* (workerId: string) {
    expectedIdleScans.add(workerId);
    yield* publishActivity;
  });

  const beginIdleScan = Effect.fnUntraced(function* () {
    const snapshot = yield* idleSnapshot();
    return snapshot.revision;
  });

  const finishIdleScan = Effect.fnUntraced(function* (workerId: string, revision: number) {
    finishedIdleScans.set(workerId, revision);
    yield* publishActivity;
  });

  // Idle is a snapshot, not a timer: no persisted pending/processing row of any
  // kind, and every registered backfill scan has finished after the last mutation.
  const waitForIdle = () =>
    Effect.scoped(
      Effect.gen(function* () {
        const wake = yield* PubSub.subscribe(activity);
        for (;;) {
          const snapshot = yield* idleSnapshot();
          const scansFinished =
            expectedIdleScans.size >= requiredIdleScans &&
            [...expectedIdleScans].every(
              (workerId) => (finishedIdleScans.get(workerId) ?? -1) >= snapshot.revision,
            );
          if (snapshot.unfinished === 0 && scansFinished) return undefined;
          yield* PubSub.take(wake);
        }
      }),
    );

  return {
    notify,
    enqueued,
    enqueue,
    getForItems,
    getForItem,
    countActive,
    countUnfinished,
    expectIdleScan,
    beginIdleScan,
    finishIdleScan,
    waitForIdle,
    enqueueOcr,
    claimNext,
    renew,
    complete,
    fail,
    release,
    updateProgress,
    retry,
    recoverAfterExclusiveStartup,
    recoverExpired,
  };
});

export class JobQueue extends Context.Service<
  JobQueue,
  Effect.Success<ReturnType<typeof makeJobQueue>>
>()("inkling/storage/JobQueue") {}
