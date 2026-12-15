import { afterAll, afterEach, expect, test } from "bun:test";
import { WorkerError } from "@inkling/contracts/jobs";
import { Duration, Effect } from "effect";
import { storageFailure } from "./errors.ts";
import { PDF_THUMBNAIL_JOB } from "./jobs.ts";
import { closeAll, removeTemporaryRoots, temporaryLibrary } from "./test-helpers.ts";
import { JobPostponed } from "./worker.ts";

afterEach(closeAll);
afterAll(removeTemporaryRoots);

test("the worker leaves unregistered kinds queued instead of blocking capture", async () => {
  const { library } = await temporaryLibrary();
  library.db
    .prepare(
      "INSERT INTO items (id, kind, created_at, updated_at) VALUES ('pending-item', 'pdf', 1, 1)",
    )
    .run();
  await library.jobs.enqueue("pending-item", "ocr_pdf_page");
  const worker = await library.worker({ processors: {} });
  await worker.drain();
  expect((await library.jobs.getForItem("pending-item"))[0]?.status).toBe("pending");
  expect(await library.jobs.countActive()).toBe(1);
});

// regression: quitting mid-job used to leave the job in processing until its lease ran out.
test("stopping the worker hands its running job back without spending a retry", async () => {
  const { library } = await temporaryLibrary();
  library.db
    .prepare(
      "INSERT INTO items (id, kind, created_at, updated_at) VALUES ('first-item', 'note', 1, 1), ('next-item', 'note', 2, 2)",
    )
    .run();
  await library.jobs.enqueue("first-item", "blocked");
  await library.jobs.enqueue("next-item", "blocked");

  const started = Promise.withResolvers<void>();
  let processed = 0;
  const worker = await library.worker({
    processors: {
      blocked: () =>
        Effect.sync(() => {
          processed += 1;
          started.resolve();
        }).pipe(Effect.andThen(Effect.never)),
    },
  });
  const stop = worker.start();
  await started.promise;
  await stop();

  expect(processed).toBe(1);
  expect(
    library.db
      .prepare("SELECT item_id, status, retry_count, worker_id FROM jobs ORDER BY item_id")
      .all(),
  ).toEqual([
    { item_id: "first-item", status: "pending", retry_count: 0, worker_id: null },
    { item_id: "next-item", status: "pending", retry_count: 0, worker_id: null },
  ]);
});

// regression: a job that could not reach the worker process failed and spent its retries.
test("a postponed job goes back to pending unspent and waits for the lane to be ready", async () => {
  const { library } = await temporaryLibrary();
  library.db
    .prepare(
      "INSERT INTO items (id, kind, created_at, updated_at) VALUES ('waiting-item', 'note', 1, 1)",
    )
    .run();
  await library.jobs.enqueue("waiting-item", "needs-worker");

  let gate = Promise.resolve();
  const reopen = Promise.withResolvers<void>();
  const waiting = Promise.withResolvers<void>();
  let readyChecks = 0;
  let runs = 0;
  const worker = await library.worker({
    ready: Effect.promise(() => {
      readyChecks += 1;
      if (readyChecks === 2) waiting.resolve();
      return gate;
    }),
    processors: {
      "needs-worker": () =>
        Effect.suspend(() => {
          runs += 1;
          if (runs > 1) return Effect.void;
          gate = reopen.promise;
          return Effect.fail(new JobPostponed({ reason: "the worker process is not running" }));
        }),
    },
  });
  const drained = worker.drain();
  await waiting.promise;
  expect((await library.jobs.getForItem("waiting-item"))[0]).toMatchObject({
    status: "pending",
    retryCount: 0,
  });

  reopen.resolve();
  await drained;
  expect(runs).toBe(2);
  expect((await library.jobs.getForItem("waiting-item"))[0]).toMatchObject({
    status: "completed",
    retryCount: 0,
  });
});

// regression: a hung decoder or model call used to hold the worker forever.
test("a job that outlives its kind's timeout fails instead of holding the worker", async () => {
  const { library } = await temporaryLibrary();
  library.db
    .prepare(
      "INSERT INTO items (id, kind, created_at, updated_at) VALUES ('hung-item', 'note', 1, 1)",
    )
    .run();
  await library.jobs.enqueue("hung-item", "hung");
  const worker = await library.worker({
    processors: { hung: () => Effect.never },
    timeouts: { hung: Duration.millis(1) },
  });
  await worker.drain();

  expect((await library.jobs.getForItem("hung-item"))[0]).toMatchObject({
    status: "failed",
    retryCount: 3,
    errorMessage: expect.stringContaining("hung timed out"),
  });
});

test("a processor failure records the storage message, not the SQL client's summary", async () => {
  const { library } = await temporaryLibrary();
  library.db
    .prepare(
      "INSERT INTO items (id, kind, created_at, updated_at) VALUES ('broken-item', 'note', 1, 1)",
    )
    .run();
  await library.jobs.enqueue("broken-item", "broken");
  const worker = await library.worker({
    processors: { broken: () => storageFailure("item not found") },
  });
  await worker.drain();
  expect((await library.jobs.getForItem("broken-item"))[0]).toMatchObject({
    status: "failed",
    errorMessage: "item not found",
  });
});

test("a running worker wakes when its kind is queued instead of waiting for a poll", async () => {
  const { library } = await temporaryLibrary();
  library.db
    .prepare(
      "INSERT INTO items (id, kind, created_at, updated_at) VALUES ('wake-item', 'note', 1, 1)",
    )
    .run();
  const processed = Promise.withResolvers<string>();
  const worker = await library.worker({
    processors: { wake: (job) => Effect.sync(() => processed.resolve(job.itemId)) },
    pollInterval: Duration.hours(1),
  });
  const stop = worker.start();
  await library.jobs.enqueue("wake-item", "wake");
  expect(await processed.promise).toBe("wake-item");
  await stop();
});

test("the worker admits idle work only when nothing processable is pending and drains it without polling", async () => {
  const { library } = await temporaryLibrary();
  library.db
    .prepare(
      "INSERT INTO items (id, kind, created_at, updated_at) VALUES ('a', 'note', 1, 1), ('b', 'note', 2, 2)",
    )
    .run();
  await library.jobs.enqueue("a", "queued");
  await library.jobs.enqueue("b", "unregistered");
  const order: string[] = [];
  let idleCalls = 0;
  const worker = await library.worker({
    processors: {
      queued: (job) => Effect.sync(() => order.push(`queued:${job.itemId}`)),
      idle: (job) => Effect.sync(() => order.push(`idle:${job.itemId}`)),
    },
    onIdle: () =>
      Effect.suspend(() => {
        idleCalls += 1;
        return idleCalls <= 2
          ? Effect.promise(() => library.jobs.enqueue("a", "idle"))
          : Effect.void;
      }),
  });
  await worker.drain();

  expect(order).toEqual(["queued:a", "idle:a", "idle:a"]);
  expect(idleCalls).toBe(3);
  expect((await library.jobs.getForItem("b"))[0]?.status).toBe("pending");
});

async function settled(promise: Promise<unknown>) {
  let done = false;
  void promise.then(
    () => {
      done = true;
    },
    () => {
      done = true;
    },
  );
  await new Promise<void>((resolve) => setTimeout(resolve, 0));
  return done;
}

test("queue idle counts silent media jobs even when the UI-facing count does not", async () => {
  const { library } = await temporaryLibrary();
  library.db
    .prepare(
      "INSERT INTO items (id, kind, created_at, updated_at) VALUES ('silent-item', 'pdf', 1, 1)",
    )
    .run();
  await library.jobs.enqueue("silent-item", PDF_THUMBNAIL_JOB);
  const worker = await library.worker({
    processors: { [PDF_THUMBNAIL_JOB]: () => Effect.void },
  });

  const idle = library.jobs.waitForIdle();
  expect(await settled(idle)).toBe(false);
  await worker.drain();
  await idle;
  expect(await library.jobs.countUnfinished()).toBe(0);
});

test("queue idle waits for startup idle work and follow-up jobs an earlier job enqueues", async () => {
  const { library } = await temporaryLibrary({ jobQueue: { requiredIdleScans: 1 } });
  library.db
    .prepare(
      "INSERT INTO items (id, kind, created_at, updated_at) VALUES ('backfilled-item', 'note', 1, 1)",
    )
    .run();
  const idle = library.jobs.waitForIdle();
  expect(await settled(idle)).toBe(false);
  let scans = 0;
  const worker = await library.worker({
    processors: {
      backfilled: (job) => Effect.promise(() => library.jobs.enqueue(job.itemId, "follow-up")),
      "follow-up": () => Effect.void,
    },
    onIdle: () => {
      scans += 1;
      return scans === 1
        ? Effect.promise(() => library.jobs.enqueue("backfilled-item", "backfilled"))
        : Effect.void;
    },
  });

  expect(await settled(idle)).toBe(false);
  await worker.drain();
  await idle;

  expect(scans).toBe(2);
  expect(library.db.prepare("SELECT kind, status FROM jobs ORDER BY rowid").all()).toEqual([
    { kind: "backfilled", status: "completed" },
    { kind: "follow-up", status: "completed" },
  ]);
});

test("queue idle waits across a retry delay but not for a terminal failure", async () => {
  let now = 1_000;
  const { library } = await temporaryLibrary({
    jobQueue: { now: () => now, retryDelaysMillis: [1_000] },
  });
  library.db
    .prepare(
      "INSERT INTO items (id, kind, created_at, updated_at) VALUES ('retrying-item', 'note', 1, 1), ('terminal-item', 'note', 2, 2)",
    )
    .run();
  await library.jobs.enqueue("retrying-item", "flaky");
  await library.jobs.enqueue("terminal-item", "broken");
  let flakyAttempts = 0;
  const worker = await library.worker({
    processors: {
      flaky: () =>
        Effect.suspend(() => {
          flakyAttempts += 1;
          return flakyAttempts === 1 ? Effect.fail(new Error("temporary")) : Effect.void;
        }),
      broken: () => Effect.fail(new WorkerError({ message: "broken", permanent: true })),
    },
  });

  await worker.drain();
  expect(library.db.prepare("SELECT kind, status FROM jobs ORDER BY rowid").all()).toEqual([
    { kind: "flaky", status: "pending" },
    { kind: "broken", status: "failed" },
  ]);
  const idle = library.jobs.waitForIdle();
  expect(await settled(idle)).toBe(false);

  now += 1_000;
  await worker.drain();
  await idle;
  expect(flakyAttempts).toBe(2);
  expect(await library.jobs.countUnfinished()).toBe(0);
});

test("a queue mutation during a backfill scan makes that scan stale", async () => {
  const { library } = await temporaryLibrary({ jobQueue: { requiredIdleScans: 1 } });
  library.db
    .prepare(
      "INSERT INTO items (id, kind, created_at, updated_at) VALUES ('scan-item', 'note', 1, 1)",
    )
    .run();
  const scanStarted = Promise.withResolvers<void>();
  const finishScan = Promise.withResolvers<void>();
  let scans = 0;
  const worker = await library.worker({
    processors: { mutation: () => Effect.void },
    onIdle: () => {
      scans += 1;
      if (scans !== 1) return Effect.void;
      scanStarted.resolve();
      return Effect.promise(() => finishScan.promise);
    },
  });

  const idle = library.jobs.waitForIdle();
  const firstDrain = worker.drain();
  await scanStarted.promise;
  const jobId = await library.jobs.enqueue("scan-item", "mutation");
  const claimed = await library.jobs.claimNext("outside-worker", ["mutation"]);
  expect(claimed?.id).toBe(jobId);
  expect(await library.jobs.complete(jobId, "outside-worker")).toBe(true);
  finishScan.resolve();
  await firstDrain;

  expect(await settled(idle)).toBe(false);
  await worker.drain();
  await idle;
  expect(scans).toBe(2);
});
