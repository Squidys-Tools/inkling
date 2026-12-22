import { randomUUID } from "node:crypto";
import { Cause, Data, Duration, Effect, Exit, Option, PubSub, Schedule } from "effect";
import type { Job } from "@inkling/contracts";
import { log } from "@inkling/rpc-electron/log";
import { WorkerError } from "@inkling/contracts/jobs";
import { errorMessage } from "./errors.ts";
import type { JobTally } from "./job-tally.ts";
import { JOB_LEASE_MILLIS, JobQueue } from "./jobs.ts";

/** A job that cannot run yet goes back to pending without spending one of its retries. */
export class JobPostponed extends Data.TaggedError("JobPostponed")<{ readonly reason: string }> {}

const isPostponed = (cause: Cause.Cause<unknown>) =>
  Option.exists(Cause.findErrorOption(cause), (error) => error instanceof JobPostponed);

export type Processor<R> = (job: Job, workerId: string) => Effect.Effect<unknown, unknown, R>;

export type WorkerOptions<R> = {
  processors: Record<string, Processor<R>>;
  // Kinds whose jobs on the same item this lane waits for, when more than the ones it runs.
  itemKinds?: ReadonlyArray<string>;
  // A hung model, decoder, or fetch fails its job after this long instead of
  // holding the worker forever. Kinds without an entry get `defaultTimeout`.
  timeouts?: Partial<Record<string, Duration.Input>>;
  pollInterval?: Duration.Input;
  workerId?: string;
  // Runs when nothing is claimable, so backfills only queue work while the worker is free.
  onIdle?: () => Effect.Effect<unknown, unknown, R>;
  // Waited before each claim, so a postponed job is not claimed again until it can run.
  ready?: Effect.Effect<void, never, R>;
  /** Hears of every job this worker runs, for the log. */
  tally?: JobTally;
};

const defaultTimeout = Duration.minutes(30);

export const makeWorker = Effect.fnUntraced(function* <R>({
  processors,
  itemKinds,
  timeouts = {},
  pollInterval = Duration.seconds(5),
  workerId = randomUUID(),
  onIdle,
  ready = Effect.void,
  tally,
}: WorkerOptions<R>) {
  const jobs = yield* JobQueue;
  const kinds = Object.keys(processors);
  if (onIdle) yield* jobs.expectIdleScan(workerId);

  const claim = Effect.gen(function* () {
    yield* ready;
    const claimed = yield* jobs.claimNext(workerId, kinds, itemKinds);
    if (claimed) return { job: claimed, idleScanRevision: undefined };
    let scanSucceeded = false;
    let scanRevision: number | undefined;
    if (onIdle) {
      scanRevision = yield* jobs.beginIdleScan();
      yield* onIdle().pipe(
        Effect.tap(() =>
          Effect.sync(() => {
            scanSucceeded = true;
          }),
        ),
        Effect.catchCause((cause) => Effect.logWarning("job backfill failed", cause)),
      );
    }
    return {
      job: yield* jobs.claimNext(workerId, kinds, itemKinds),
      idleScanRevision: scanSucceeded ? scanRevision : undefined,
    };
  });

  const heartbeat = (job: Job) =>
    jobs
      .renew(job.id, workerId)
      .pipe(Effect.ignore, Effect.schedule(Schedule.spaced(Duration.millis(JOB_LEASE_MILLIS / 2))));

  const process = (job: Job) => {
    const duration = timeouts[job.kind] ?? defaultTimeout;
    return processors[job.kind](job, workerId).pipe(
      Effect.timeoutOrElse({
        duration,
        orElse: () =>
          Effect.fail(
            new Error(
              `${job.kind} timed out after ${Duration.format(Duration.fromInputUnsafe(duration))}`,
            ),
          ),
      }),
    );
  };

  // Interrupting the worker hands its current job back as pending, so quitting
  // mid-job neither strands it in processing nor spends one of its retries.
  // Only the processor is interruptible: a finished job always records its result.
  const runJob = (job: Job) =>
    Effect.uninterruptibleMask((restore) =>
      Effect.scoped(
        Effect.gen(function* () {
          yield* Effect.forkScoped(heartbeat(job));
          const started = performance.now();
          const ended = tally?.start(job.kind);
          const exit = yield* Effect.exit(restore(process(job)));
          ended?.(
            Exit.isSuccess(exit)
              ? "done"
              : isPostponed(exit.cause) || Cause.hasInterruptsOnly(exit.cause)
                ? undefined
                : "failed",
          );
          if (Exit.isSuccess(exit)) yield* jobs.complete(job.id, workerId);
          else if (isPostponed(exit.cause)) yield* jobs.release(job.id, workerId);
          else if (!Cause.hasInterruptsOnly(exit.cause)) {
            const error = Cause.squash(exit.cause);
            const permanent = error instanceof WorkerError && error.permanent === true;
            const fields = {
              kind: job.kind,
              attempt: job.retryCount + 1,
              givenUp: permanent || job.retryCount >= job.maxRetries,
              took: Math.round(performance.now() - started),
            };
            log("warn", "job failed", fields, error);
            yield* jobs.fail(job.id, workerId, errorMessage(error), { permanent });
          }
        }),
      ),
    ).pipe(Effect.onInterrupt(() => jobs.release(job.id, workerId).pipe(Effect.ignore)));

  const drain = Effect.gen(function* () {
    for (;;) {
      const { job, idleScanRevision } = yield* claim;
      if (!job) {
        if (onIdle && idleScanRevision !== undefined) {
          yield* jobs.finishIdleScan(workerId, idleScanRevision);
        }
        return;
      }
      yield* runJob(job);
    }
  });

  const run = Effect.gen(function* () {
    const wake = yield* PubSub.subscribe(jobs.enqueued);
    const workQueued = PubSub.takeAll(wake).pipe(
      Effect.repeat({ until: (queued) => queued.some((kind) => kinds.includes(kind)) }),
    );
    yield* jobs.recoverExpired();
    return yield* drain.pipe(
      Effect.catchCause((cause) => Effect.logError("job worker failed", cause)),
      Effect.andThen(Effect.raceFirst(workQueued, Effect.sleep(pollInterval))),
      Effect.forever,
    );
  });

  return { workerId, drain, run: Effect.scoped(run) };
});
