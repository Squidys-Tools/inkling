import { log } from "./log.ts";

const every = 2_000;
const worthLogging = 1_000;

/**
 * Logs when this process was too busy to answer for a second or more. A computer that slept looks
 * the same from here, so the processor time spent meanwhile (`cpu`) is there to tell them apart.
 */
export function watchStalls() {
  let due = performance.now() + every;
  let before = process.cpuUsage();
  const timer = setInterval(() => {
    const now = performance.now();
    const late = Math.round(now - due);
    if (late >= worthLogging) {
      const { user, system } = process.cpuUsage(before);
      log("warn", "stopped answering", { took: late, cpu: Math.round((user + system) / 1_000) });
    }
    due = now + every;
    before = process.cpuUsage();
  }, every);
  timer.unref();
}
