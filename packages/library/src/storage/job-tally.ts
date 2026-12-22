import { log } from "@inkling/rpc-electron/log";

type JobOutcome = "done" | "failed";

/** Runs `report` unless it is called off within ten seconds. */
function afterQuiet(report: () => void) {
  const timer = setTimeout(report, 10_000);
  timer.unref?.();
  return () => clearTimeout(timer);
}

/**
 * One line for each stretch of background work instead of one for each job: a large import runs
 * thousands. A stretch is over once nothing has run for a while, which `whenQuiet` decides.
 */
export function createJobTally({ whenQuiet = afterQuiet } = {}) {
  let running = 0;
  let started = 0;
  let ended = 0;
  let counts = { done: 0, failed: 0 };
  let slowest = { kind: "", took: 0 };
  let keepGoing = () => {};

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
      keepGoing();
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
        keepGoing = whenQuiet(report);
      };
    },
  };
}
export type JobTally = ReturnType<typeof createJobTally>;
