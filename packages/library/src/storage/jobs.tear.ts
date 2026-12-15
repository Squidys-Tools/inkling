import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { Effect, Layer, ManagedRuntime } from "effect";
import { SqliteClient } from "@effect/sql-sqlite-node";
import { JOB_LEASE_MILLIS, JobQueue, makeJobQueue } from "./jobs.ts";
import { openDatabase } from "./schema.ts";

type WorkerId = "worker-a" | "worker-b";
type ItemId = "item-a" | "item-b";
type Lane = "main" | "thumb";
type JobKind = "ocr_image" | "generate_embedding" | "image_thumbnail";
type LifecycleMode = "complete" | "fail" | "permanentFail" | "release" | "renew";
type RecoverMode = "expired" | "startup";
type RoundClass = "produce" | "lifecycle" | "recovery";

type Act =
  | { op: "enqueue"; item: ItemId; kind: JobKind }
  | { op: "claim"; worker: WorkerId; lane: Lane }
  | { op: "lifecycle"; worker: WorkerId; mode: LifecycleMode; job: string }
  | { op: "retry"; job: string }
  | { op: "recover"; mode: RecoverMode; advance: number };

type Reply =
  | { op: "enqueue"; ref: string }
  | {
      op: "claim";
      job: { ref: string; itemId: string; kind: string; owner: string | null } | null;
    }
  | { op: "lifecycle"; ref: string; ok: boolean }
  | { op: "retry"; ref: string; ok: boolean }
  | { op: "recover"; mode: RecoverMode; count: number; callNow: number }
  | { op: "stale-target" }
  | { op: "error"; message: string };

type SnapshotJob = {
  ref: string;
  order: number;
  itemId: string;
  kind: string;
  status: string;
  retryCount: number;
  maxRetries: number;
  worker: string | null;
  leaseDelta: number | null;
};

type Snapshot = {
  now: number;
  jobs: SnapshotJob[];
  latest: { ref: string; itemId: string; kind: string }[];
};

type RoundEvent =
  | { type: "claim"; worker: WorkerId; lane: Lane; ref: string | null }
  | { type: "lifecycle"; worker: WorkerId; mode: LifecycleMode; ref: string; ok: boolean }
  | { type: "retry"; ref: string; ok: boolean }
  | { type: "recover"; mode: RecoverMode; count: number; callNow: number };

type StartJob = {
  order: number;
  itemId: string;
  kind: string;
  status: string;
  retryCount: number;
  maxRetries: number;
  owner: string | null;
  leaseDelta: number | null;
};

type State = {
  roundStep: number;
  roundClass: RoundClass | null;
  roundStartNow: number;
  startJobs: Record<string, StartJob>;
  events: RoundEvent[];
};

type App = {
  jobs: JobQueue["Service"];
  run: <A, E>(effect: Effect.Effect<A, E, never>) => Promise<A>;
  db: DatabaseSync;
  clock: { now: number };
  idsByRef: Map<string, string>;
  close: () => Promise<void>;
};

const MAIN_KINDS = ["ocr_image", "generate_embedding"] as const;
const THUMB_KINDS = ["image_thumbnail"] as const;
const RETRY_DELAYS = [10, 20, 30] as const;
let openedTrials = 0;

function laneOf(kind: string): Lane | null {
  if ((MAIN_KINDS as readonly string[]).includes(kind)) return "main";
  if ((THUMB_KINDS as readonly string[]).includes(kind)) return "thumb";
  return null;
}

function field(row: unknown, name: string) {
  if (typeof row !== "object" || row === null || !(name in row)) {
    throw new Error(`a job row did not have ${name}`);
  }
  return (row as Record<string, unknown>)[name];
}

function numeric(row: unknown, name: string) {
  const value = field(row, name);
  if (typeof value !== "number" && typeof value !== "bigint" && value !== null) {
    throw new Error(`a job row had a non-numeric ${name}`);
  }
  return value === null ? null : Number(value);
}

function text(row: unknown, name: string) {
  const value = field(row, name);
  if (typeof value !== "string" && value !== null) {
    throw new Error(`a job row had a non-text ${name}`);
  }
  return value;
}

function refFor(app: App, id: string) {
  const row = app.db.prepare("SELECT rowid AS order_index FROM jobs WHERE id = ?").get(id);
  const order = numeric(row, "order_index");
  if (order === null) throw new Error("a queue reply named a missing job");
  const ref = `job-${order}`;
  app.idsByRef.set(ref, id);
  return ref;
}

function jobIdFor(app: App, ref: string) {
  return app.idsByRef.get(ref) ?? null;
}

function cleanError(error: unknown) {
  const message = error instanceof Error ? error.message : String(error);
  return message.replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/gi, "<id>");
}

function roundClass(action: Act): RoundClass {
  if (action.op === "enqueue" || action.op === "claim") return "produce";
  if (action.op === "lifecycle") return "lifecycle";
  return "recovery";
}

function startJob(job: SnapshotJob): StartJob {
  return {
    order: job.order,
    itemId: job.itemId,
    kind: job.kind,
    status: job.status,
    retryCount: job.retryCount,
    maxRetries: job.maxRetries,
    owner: job.worker,
    leaseDelta: job.leaseDelta,
  };
}

const queue = host<App, Act, Reply, Snapshot>({
  open: async (ctx) => {
    const clock = { now: 1_000 };
    openedTrials += 1;
    const filename = join(ctx.dataDir, `queue-${openedTrials}.sqlite3`);
    const setup = openDatabase(filename, { syncToDisk: false });
    setup.db.close();
    const layer = Layer.effect(
      JobQueue,
      makeJobQueue({ now: () => clock.now, retryDelaysMillis: RETRY_DELAYS }),
    ).pipe(Layer.provideMerge(SqliteClient.layer({ filename })));
    const runtime = ManagedRuntime.make(layer);
    const run = <A, E>(effect: Effect.Effect<A, E, JobQueue>) => runtime.runPromise(effect);
    const jobs = await run(
      Effect.gen(function* () {
        return yield* JobQueue;
      }),
    );
    const db = new DatabaseSync(filename);
    db.exec("PRAGMA busy_timeout = 5000");
    db.prepare(
      "INSERT INTO items (id, kind, created_at, updated_at) VALUES (?, 'image', 1, 1)",
    ).run("item-a");
    db.prepare(
      "INSERT INTO items (id, kind, created_at, updated_at) VALUES (?, 'image', 1, 1)",
    ).run("item-b");
    return {
      jobs,
      run,
      db,
      clock,
      idsByRef: new Map(),
      close: async () => {
        try {
          db.close();
        } finally {
          await runtime.dispose();
        }
      },
    };
  },
  act: async (app, action) => {
    try {
      switch (action.op) {
        case "enqueue": {
          const id = await app.run(app.jobs.enqueue(action.item, action.kind));
          return { op: "enqueue", ref: refFor(app, id) };
        }
        case "claim": {
          const kinds = action.lane === "main" ? MAIN_KINDS : THUMB_KINDS;
          const claimed = await app.run(app.jobs.claimNext(action.worker, kinds));
          if (!claimed) return { op: "claim", job: null };
          const row = app.db.prepare("SELECT worker_id FROM jobs WHERE id = ?").get(claimed.id);
          return {
            op: "claim",
            job: {
              ref: refFor(app, claimed.id),
              itemId: claimed.itemId,
              kind: claimed.kind,
              owner: text(row, "worker_id"),
            },
          };
        }
        case "lifecycle": {
          const jobId = jobIdFor(app, action.job);
          if (!jobId) return { op: "stale-target" };
          const ok =
            action.mode === "complete"
              ? await app.run(app.jobs.complete(jobId, action.worker))
              : action.mode === "fail"
                ? await app.run(app.jobs.fail(jobId, action.worker, "temporary"))
                : action.mode === "permanentFail"
                  ? await app.run(
                      app.jobs.fail(jobId, action.worker, "permanent", { permanent: true }),
                    )
                  : action.mode === "release"
                    ? await app.run(app.jobs.release(jobId, action.worker))
                    : await app.run(app.jobs.renew(jobId, action.worker));
          return { op: "lifecycle", ref: action.job, ok };
        }
        case "retry": {
          const jobId = jobIdFor(app, action.job);
          if (!jobId) return { op: "stale-target" };
          return { op: "retry", ref: action.job, ok: await app.run(app.jobs.retry(jobId)) };
        }
        case "recover": {
          app.clock.now += action.advance;
          const callNow = app.clock.now;
          const count =
            action.mode === "expired"
              ? await app.run(app.jobs.recoverExpired())
              : await app.run(app.jobs.recoverAfterExclusiveStartup());
          return { op: "recover", mode: action.mode, count, callNow };
        }
      }
    } catch (error) {
      return { op: "error", message: cleanError(error) };
    }
  },
  observe: async (app) => {
    const rows: unknown[] = app.db
      .prepare(
        `SELECT rowid AS order_index, id, item_id, kind, status, retry_count, max_retries,
          worker_id, lease_until
        FROM jobs ORDER BY rowid`,
      )
      .all();
    const latest = await app.run(app.jobs.getForItems(["item-a", "item-b"]));
    return {
      now: app.clock.now,
      latest: latest.map((job) => ({
        ref: refFor(app, job.id),
        itemId: job.itemId,
        kind: job.kind,
      })),
      jobs: rows.map((row) => {
        const order = numeric(row, "order_index");
        if (order === null) throw new Error("a job row had no rowid");
        const id = text(row, "id");
        if (id === null) throw new Error("a job row had no id");
        const ref = `job-${order}`;
        app.idsByRef.set(ref, id);
        const leaseUntil = numeric(row, "lease_until");
        return {
          ref,
          order,
          itemId: text(row, "item_id") ?? "",
          kind: text(row, "kind") ?? "",
          status: text(row, "status") ?? "",
          retryCount: numeric(row, "retry_count") ?? 0,
          maxRetries: numeric(row, "max_retries") ?? 0,
          worker: text(row, "worker_id"),
          leaseDelta: leaseUntil === null ? null : leaseUntil - app.clock.now,
        };
      }),
    };
  },
  close: async (app) => {
    await app.close();
  },
});

export default test<Act, State, { queue: typeof queue }>({
  id: "job-queue-lifecycle",
  maxSteps: 14,
  concurrency: 2,
  hosts: { queue },
  state: () => ({
    roundStep: 0,
    roundClass: null,
    roundStartNow: 0,
    startJobs: {},
    events: [],
  }),
  choices(w): Choice<Act>[] {
    const jobs = w.snapshots.queue.jobs;
    const processing = jobs.filter((job) => job.status === "processing");
    const failed = jobs.filter((job) => job.status === "failed");
    const waitingRetry = jobs.some((job) => job.status === "pending" && (job.leaseDelta ?? 0) > 0);
    const upcomingStep = w.step + 1;
    const phase = upcomingStep % 3;

    if (phase === 1 && processing.length > 0) {
      const choices: Choice<Act>[] = [];
      for (const job of processing.slice(0, 4)) {
        const owner = job.worker === "worker-b" ? "worker-b" : "worker-a";
        const other = owner === "worker-a" ? "worker-b" : "worker-a";
        choices.push(
          choice<Act>({ op: "lifecycle", worker: owner, mode: "complete", job: job.ref }, 5),
          choice<Act>({ op: "lifecycle", worker: owner, mode: "fail", job: job.ref }, 4),
          choice<Act>({ op: "lifecycle", worker: owner, mode: "release", job: job.ref }, 2),
          choice<Act>({ op: "lifecycle", worker: owner, mode: "renew", job: job.ref }, 2),
          choice<Act>({ op: "lifecycle", worker: owner, mode: "permanentFail", job: job.ref }, 1),
          choice<Act>({ op: "lifecycle", worker: other, mode: "complete", job: job.ref }, 1),
          choice<Act>({ op: "lifecycle", worker: other, mode: "fail", job: job.ref }, 1),
        );
      }
      return choices;
    }

    if (phase === 2 && (processing.length > 0 || failed.length > 0 || waitingRetry)) {
      const startupRound = Math.floor(upcomingStep / 3) % 2 === 1;
      const choices: Choice<Act>[] = startupRound
        ? [choice<Act>({ op: "recover", mode: "startup", advance: 0 }, 5)]
        : [
            choice<Act>({ op: "recover", mode: "expired", advance: 0 }, 3),
            choice<Act>({ op: "recover", mode: "expired", advance: 9 }, 3),
            choice<Act>({ op: "recover", mode: "expired", advance: 10 }, 3),
            choice<Act>({ op: "recover", mode: "expired", advance: 300_001 }, 2),
          ];
      for (const job of failed.slice(0, 4)) {
        choices.push(choice<Act>({ op: "retry", job: job.ref }, 4));
      }
      return choices;
    }

    return [
      choice<Act>({ op: "enqueue", item: "item-a", kind: "ocr_image" }, 5),
      choice<Act>({ op: "enqueue", item: "item-a", kind: "generate_embedding" }, 3),
      choice<Act>({ op: "enqueue", item: "item-a", kind: "image_thumbnail" }, 2),
      choice<Act>({ op: "enqueue", item: "item-b", kind: "ocr_image" }, 5),
      choice<Act>({ op: "enqueue", item: "item-b", kind: "generate_embedding" }, 3),
      choice<Act>({ op: "enqueue", item: "item-b", kind: "image_thumbnail" }, 2),
      choice<Act>({ op: "claim", worker: "worker-a", lane: "main" }, 4),
      choice<Act>({ op: "claim", worker: "worker-b", lane: "main" }, 4),
      choice<Act>({ op: "claim", worker: "worker-a", lane: "thumb" }, 1),
      choice<Act>({ op: "claim", worker: "worker-b", lane: "thumb" }, 1),
    ];
  },
  act(w, action) {
    if (w.state.roundStep !== w.step) {
      w.state.roundStep = w.step;
      w.state.roundClass = roundClass(action);
      w.state.roundStartNow = w.snapshots.queue.now;
      w.state.startJobs = Object.fromEntries(
        w.snapshots.queue.jobs.map((job) => [job.ref, startJob(job)]),
      );
      w.state.events = [];
    }
    w.hosts.queue.send(action);
  },
  reply(w, sent, reply) {
    const result = reply as Reply;
    assert(result.op !== "error", "action-error-free", JSON.stringify(result));
    if (result.op === "stale-target") return;
    if (result.op === "claim") {
      w.state.events.push({
        type: "claim",
        worker: sent.action.op === "claim" ? sent.action.worker : "worker-a",
        lane: sent.action.op === "claim" ? sent.action.lane : "main",
        ref: result.job?.ref ?? null,
      });
    } else if (result.op === "lifecycle") {
      w.state.events.push({
        type: "lifecycle",
        worker: sent.action.op === "lifecycle" ? sent.action.worker : "worker-a",
        mode: sent.action.op === "lifecycle" ? sent.action.mode : "complete",
        ref: result.ref,
        ok: result.ok,
      });
    } else if (result.op === "retry") {
      w.state.events.push({ type: "retry", ref: result.ref, ok: result.ok });
    } else if (result.op === "recover") {
      w.state.events.push({
        type: "recover",
        mode: result.mode,
        count: result.count,
        callNow: result.callNow,
      });
    }
  },
  check(w) {
    const jobs = w.snapshots.queue.jobs;
    const jobsByRef = new Map(jobs.map((job) => [job.ref, job]));

    const activeKeys = new Map<string, number>();
    for (const job of jobs) {
      if (job.status !== "pending" && job.status !== "processing") continue;
      const key = `${job.itemId}\0${job.kind}`;
      activeKeys.set(key, (activeKeys.get(key) ?? 0) + 1);
    }
    const duplicateActive = [...activeKeys.entries()].filter(([, count]) => count > 1);
    assert(
      duplicateActive.length === 0,
      "active-job-identity-unique",
      `${duplicateActive.length} item/kind pairs have more than one active job`,
    );

    const expectedLatest = new Map<string, SnapshotJob>();
    for (const job of jobs) {
      if (laneOf(job.kind) !== "main") continue;
      expectedLatest.set(`${job.itemId}\0${job.kind}`, job);
    }
    const visibleLatest = new Map(
      w.snapshots.queue.latest.map((job) => [`${job.itemId}\0${job.kind}`, job.ref]),
    );
    const wrongLatest = [...expectedLatest.entries()].filter(
      ([key, job]) => visibleLatest.get(key) !== job.ref,
    );
    assert(
      wrongLatest.length === 0 && visibleLatest.size === expectedLatest.size,
      "latest-job-visible",
      `latest visible jobs mismatch: ${wrongLatest
        .map(
          ([key, job]) => `${key} should be ${job.ref} got ${visibleLatest.get(key) ?? "missing"}`,
        )
        .join(";")}`,
    );

    const successfulClaims = w.state.events.flatMap((event) =>
      event.type === "claim" && event.ref !== null ? [event] : [],
    );
    assert(
      new Set(successfulClaims.map((event) => event.ref)).size === successfulClaims.length,
      "round-transitions-exclusive",
      `one round claimed the same job more than once: ${successfulClaims.map((event) => event.ref).join(",")}`,
    );

    if (w.state.roundClass === "produce") {
      for (const event of successfulClaims) {
        const ref = event.ref;
        if (ref === null) continue;
        const start = w.state.startJobs[ref];
        // A job enqueued in this round has no round-start entry. Every same-lane job present
        // at round start is earlier than it, and nothing in a produce round can unblock it:
        // pending only becomes processing, which blocks just as much.
        const final = jobsByRef.get(ref);
        const itemId = start?.itemId ?? final?.itemId;
        const kind = start?.kind ?? final?.kind;
        const lane = kind ? laneOf(kind) : null;
        const blocked =
          lane === null ||
          itemId === undefined ||
          Object.values(w.state.startJobs).some(
            (other) =>
              other.itemId === itemId &&
              laneOf(other.kind) === lane &&
              (other.status === "processing" ||
                (other.status === "pending" && (!start || other.order < start.order))),
          );
        assert(
          event.lane === lane &&
            (!start ||
              (start.status === "pending" &&
                (start.leaseDelta === null || start.leaseDelta <= 0))) &&
            !blocked,
          "claim-order-respected",
          `${event.worker} claimed ${ref} on the ${event.lane} lane though it started ${start?.status ?? "unenqueued"}, lease ${start?.leaseDelta ?? "none"}, blocked: ${blocked}`,
        );
      }
    }

    const terminalSuccesses = new Map<string, number>();
    for (const event of w.state.events) {
      if (event.type !== "lifecycle" || !event.ok) continue;
      const start = w.state.startJobs[event.ref];
      assert(
        start?.status === "processing" && start.owner === event.worker,
        "round-transitions-exclusive",
        `${event.worker} ran ${event.mode} on ${event.ref}, owned at round start by ${start?.owner ?? "nobody"} while ${start?.status ?? "missing"}`,
      );
      if (event.mode !== "renew") {
        terminalSuccesses.set(event.ref, (terminalSuccesses.get(event.ref) ?? 0) + 1);
      }
    }
    assert(
      [...terminalSuccesses.values()].every((count) => count === 1),
      "round-transitions-exclusive",
      "more than one terminal lifecycle operation succeeded on one job in one round",
    );

    if (w.state.roundClass === "lifecycle") {
      const successful = w.state.events.filter(
        (event): event is Extract<RoundEvent, { type: "lifecycle" }> =>
          event.type === "lifecycle" && event.ok,
      );
      const terminal = successful.filter((event) => event.mode !== "renew");
      for (const event of terminal) {
        const start = w.state.startJobs[event.ref];
        const final = jobsByRef.get(event.ref);
        if (!start || !final) continue;
        const expectedRetryDelay =
          RETRY_DELAYS[start.retryCount] ?? RETRY_DELAYS[RETRY_DELAYS.length - 1];
        const valid =
          event.mode === "complete"
            ? final.status === "completed" && final.worker === null && final.leaseDelta === null
            : event.mode === "release"
              ? final.status === "pending" &&
                final.worker === null &&
                final.leaseDelta === null &&
                final.retryCount === start.retryCount
              : event.mode === "permanentFail"
                ? final.status === "failed" &&
                  final.worker === null &&
                  final.leaseDelta === null &&
                  final.retryCount === start.retryCount
                : start.retryCount < start.maxRetries
                  ? final.status === "pending" &&
                    final.worker === null &&
                    final.retryCount === start.retryCount + 1 &&
                    final.leaseDelta === expectedRetryDelay
                  : final.status === "failed" &&
                    final.worker === null &&
                    final.leaseDelta === null &&
                    final.retryCount === start.retryCount;
        assert(
          valid,
          "lifecycle-final-state",
          `${event.mode} on ${event.ref} ended as ${final.status}, retries ${start.retryCount} -> ${final.retryCount}, lease ${final.leaseDelta}`,
        );
      }
      for (const event of successful) {
        if (event.mode !== "renew") continue;
        const final = jobsByRef.get(event.ref);
        const terminalAlsoSucceeded = terminal.some((other) => other.ref === event.ref);
        if (!terminalAlsoSucceeded && final) {
          assert(
            final.status === "processing" && final.leaseDelta === JOB_LEASE_MILLIS,
            "lifecycle-final-state",
            `renew on ${event.ref} ended as ${final.status} with lease ${final.leaseDelta}`,
          );
        }
      }
    }

    const retrySuccesses = w.state.events.flatMap((event) =>
      event.type === "retry" && event.ok ? [event.ref] : [],
    );
    const retriesValid =
      new Set(retrySuccesses).size === retrySuccesses.length &&
      retrySuccesses.every((ref) => w.state.startJobs[ref]?.status === "failed");
    const supersededRetries = retrySuccesses.filter((ref) => {
      const start = w.state.startJobs[ref];
      return (
        start &&
        Object.values(w.state.startJobs).some(
          (other) =>
            other.itemId === start.itemId && other.kind === start.kind && other.order > start.order,
        )
      );
    });
    assert(
      supersededRetries.length === 0,
      "retry-only-latest",
      `superseded jobs retried: ${supersededRetries.join(",")}`,
    );
    const processingEntriesAtStart = Object.entries(w.state.startJobs).filter(
      ([, job]) => job.status === "processing",
    );
    const processingAtStart = processingEntriesAtStart.map(([, job]) => job);
    const recovered = w.state.events.reduce(
      (total, event) => total + (event.type === "recover" ? event.count : 0),
      0,
    );
    assert(
      retriesValid && recovered <= processingAtStart.length,
      "round-transitions-exclusive",
      `invalid retry or recovery overlap: ${recovered} recovered of ${processingAtStart.length} processing`,
    );

    if (w.state.roundClass === "recovery") {
      for (const ref of retrySuccesses) {
        const final = jobsByRef.get(ref);
        if (final) {
          assert(
            final.status === "pending" &&
              final.retryCount === 0 &&
              final.worker === null &&
              final.leaseDelta === null,
            "retry-restores-budget",
            `manual retry of ${ref} ended as ${final.status}, retries ${final.retryCount}, lease ${final.leaseDelta}`,
          );
        }
      }

      const recoverEvents = w.state.events.filter(
        (event): event is Extract<RoundEvent, { type: "recover" }> => event.type === "recover",
      );
      const modes = new Set(recoverEvents.map((event) => event.mode));
      if (modes.size === 1 && recoverEvents.length > 0) {
        const mode = recoverEvents[0].mode;
        if (mode === "startup") {
          const startupValid =
            recovered === processingAtStart.length &&
            processingEntriesAtStart.every(([ref]) => {
              const final = jobsByRef.get(ref);
              return (
                final?.status === "pending" && final.worker === null && final.leaseDelta === null
              );
            });
          assert(
            startupValid,
            "recovery-respects-leases",
            `startup recovery returned ${recovered} for ${processingAtStart.length} interrupted jobs`,
          );
        } else {
          const callNows = recoverEvents.map((event) => event.callNow);
          const eligible = Object.entries(w.state.startJobs).filter(([, start]) => {
            const leaseDelta = start.leaseDelta;
            return (
              start.status === "processing" &&
              (leaseDelta === null ||
                callNows.some((callNow) => leaseDelta <= callNow - w.state.roundStartNow))
            );
          });
          const finalStatesValid = Object.entries(w.state.startJobs).every(([ref, start]) => {
            if (start.status !== "processing") return true;
            const final = jobsByRef.get(ref);
            const shouldRecover = eligible.some(([eligibleRef]) => eligibleRef === ref);
            return shouldRecover
              ? final?.status === "pending" && final.worker === null && final.leaseDelta === null
              : final?.status === "processing";
          });
          assert(
            recovered === eligible.length && finalStatesValid,
            "recovery-respects-leases",
            `expired recovery returned ${recovered} for ${eligible.length} expired leases at ${callNows.join(",")}`,
          );
        }
      }
    }

    // Ordering is enforced where it can be violated, at claim time by claim-order-respected.
    // A terminal earlier-pending check would be unsound: retrying a failed job while its item's
    // later different-kind job is processing is legitimate, and the snapshot cannot tell when
    // the earlier job became pending. Exclusivity holds no matter how the state arose.
    const processingByLane = new Map<string, string[]>();
    for (const job of jobs) {
      if (job.status !== "processing") continue;
      const lane = laneOf(job.kind);
      if (!lane) continue;
      const key = `${job.itemId}\0${lane}`;
      processingByLane.set(key, [...(processingByLane.get(key) ?? []), job.ref]);
    }
    const concurrent = [...processingByLane.values()].filter((refs) => refs.length > 1);
    assert(
      concurrent.length === 0,
      "lane-processing-exclusive",
      `same-lane jobs processing together: ${concurrent.map((refs) => refs.join("+")).join(",")}`,
    );
  },
});
