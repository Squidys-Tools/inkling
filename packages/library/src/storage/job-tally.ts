import { log } from "@inkling/rpc-electron/log";

type JobOutcome = "done" | "failed";

/**
 * One line for each stretch of background work instead of one for each job: a large import runs
 * thousands. `quiet` is how long nothing may run before the stretch counts as over.
 */
export function createJobTally({ quiet = 10_000 } = {}) {
  let running = 0;
  let started = 0;
  let ended = 0;
  let counts = { done: 0, failed: 0 };
  let slowest = { kind: "", took: 0 };
  let timer: ReturnType<typeof setTimeout> | undefined;

  const report = () => {
    log("info", "background jobs finished", {
      ...counts,
      took: Math.round(ended - started),
      slowest: slowest.kind,
      slowestTook: Math.round(slowest.took),
    });
    counts = { done: 0, failed: 0 };
    slowest = { kind: "", took: 0 };
  };

  return {
    /** Marks a job as running, and returns what to call when it ends; without an outcome it goes back to the queue. */
    start(kind: string) {
      clearTimeout(timer);
      const began = performance.now();
      if (running === 0 && counts.done + counts.failed === 0) started = began;
      running++;
      return (outcome?: JobOutcome) => {
        ended = performance.now();
        running--;
        if (outcome) {
          counts[outcome]++;
          const took = ended - began;
          if (took > slowest.took) slowest = { kind, took };
        }
        if (running > 0 || counts.done + counts.failed === 0) return;
        timer = setTimeout(report, quiet);
        timer.unref?.();
      };
    },
  };
}
export type JobTally = ReturnType<typeof createJobTally>;
