import { log } from "@inkling/rpc-electron/log";
import { watchStalls } from "@inkling/rpc-electron/stalls";
import { app, powerMonitor } from "electron";

// The first reading comes well after the launch; then four an hour, a few KB of log a day.
const firstReading = 60_000;
const betweenReadings = 15 * 60_000;

const megabytes = (kilobytes: number) => Math.round(kilobytes / 1024);

/** How much memory each of inkling's processes holds, by the name the log uses for it. */
function logMemory() {
  const held: Record<string, number> = {};
  let total = 0;
  for (const { type, name = "", serviceName = "", memory } of app.getAppMetrics()) {
    const label =
      type === "Browser"
        ? "app"
        : type === "Tab"
          ? "page"
          : (["library", "worker"].find((part) => `${name} ${serviceName}`.includes(part)) ??
            (type === "GPU" ? "gpu" : "other"));
    held[`${label}MB`] = (held[`${label}MB`] ?? 0) + megabytes(memory.workingSetSize);
    total += megabytes(memory.workingSetSize);
  }
  log("info", "memory", { ...held, totalMB: total });
}

/** Records what explains a slow or frozen inkling: stalls, sleep and memory. Call it once Electron is ready. */
export function watchHealth() {
  watchStalls();
  powerMonitor.on("suspend", () => log("info", "the computer went to sleep"));
  powerMonitor.on("resume", () => log("info", "the computer woke up"));
  setTimeout(() => {
    logMemory();
    setInterval(logMemory, betweenReadings).unref();
  }, firstReading).unref();
}
