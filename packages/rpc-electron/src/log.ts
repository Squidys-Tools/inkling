import { writeSync } from "node:fs";
import { describeError, type ErrorSummary } from "./log-text.ts";

// inkling's one log. The process that starts the others owns the file: main on the desktop, the
// library when it is self-hosted. The rest send it their records as lines on stderr, where the
// owner also reads what a dying process prints.

export type LogLevel = "info" | "warn" | "error";
/** Numbers, flags and names from the code, such as a job's kind. Never a person's own words. */
export type LogFields = Record<string, string | number | boolean | undefined>;
export type LogRecord = {
  /** When it happened, in ms since the epoch: main can be busy when a record arrives. */
  time?: number;
  level: LogLevel;
  event: string;
  fields?: LogFields;
  error?: ErrorSummary;
};

/** The owner sets this for the processes it starts: when inkling started, in ms since the epoch. */
export const LOG_STARTED = "INKLING_LOG_STARTED";
const linePrefix = "inkling-log ";

// Unset where nothing reads the records, such as in tests and tools.
let startedAt = Number(process.env[LOG_STARTED]) || undefined;
let send: ((record: LogRecord) => void) | undefined = startedAt
  ? (record) => {
      try {
        // Straight to the descriptor: a record written just before a crash still arrives.
        writeSync(2, `${linePrefix}${JSON.stringify(record)}\n`);
      } catch {
        // The owner is gone, and with it the log.
      }
    }
  : undefined;

/** The owner's side: every record from this process goes to `write`. */
export function sendLogTo(write: (record: LogRecord) => void, started: number) {
  send = write;
  startedAt = started;
}

export function log(level: LogLevel, event: string, fields?: LogFields, error?: unknown) {
  send?.({
    time: Date.now(),
    level,
    event,
    fields,
    ...(error !== undefined && { error: describeError(error) }),
  });
}

/** A step of starting up, in ms since the app started, whichever process it happens in. */
export function launchStep(step: string, fields?: LogFields) {
  if (startedAt) log("info", step, { at: Date.now() - startedAt, ...fields });
}

/** Records what would otherwise only reach stderr. What Node.js then does is unchanged. */
export function logUncaughtErrors() {
  process.on("uncaughtExceptionMonitor", (error) => log("error", "uncaught error", {}, error));
  // Elsewhere an unhandled rejection is an uncaught error, unless something listens for it.
  if (process.versions.electron)
    process.on("unhandledRejection", (reason) => log("error", "unhandled rejection", {}, reason));
}

/** Reads a line another process printed, or null when it is not a record. */
export function parseLogLine(line: string): LogRecord | null {
  if (!line.startsWith(linePrefix)) return null;
  try {
    return JSON.parse(line.slice(linePrefix.length)) as LogRecord;
  } catch {
    return null;
  }
}
