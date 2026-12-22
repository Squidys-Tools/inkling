import {
  closeSync,
  fstatSync,
  mkdirSync,
  openSync,
  readSync,
  renameSync,
  rmSync,
  writeSync,
} from "node:fs";
import { join } from "node:path";
import { createInterface } from "node:readline";
import type { Readable } from "node:stream";
import { type LogRecord, parseLogLine } from "./log.ts";

export type LogSource = "app" | "library" | "worker" | "page";

const pad = (value: number, length = 2) => String(value).padStart(length, "0");
/** The computer's own time, as the user's clock showed it. The first line of a launch gives the zone. */
const clock = (date: Date) =>
  `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ` +
  `${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}.${pad(date.getMilliseconds(), 3)}`;

/** One record as a person reads it: a line, then its error's calls and causes indented below. */
export function formatRecord(source: LogSource, record: LogRecord, date: Date) {
  const fields = Object.entries(record.fields ?? {})
    .filter(([, value]) => value !== undefined)
    .map(([name, value]) =>
      name === "at" || name === "took" || name === "cpu"
        ? `${name}=${value}ms`
        : `${name}=${value}`,
    );
  const lines = [
    [clock(date), record.level.padEnd(5), source.padEnd(7), record.event, ...fields].join("  "),
  ];
  for (let error = record.error, lead = ""; error; error = error.cause, lead = "caused by ") {
    const said = [error.name, error.code && `(${error.code})`, error.message];
    lines.push(`    ${lead}${said.filter(Boolean).join(" ")}`);
    for (const call of error.stack ?? []) lines.push(`      at ${call}`);
  }
  // No record may start a line of its own: a newline from outside would forge one.
  return lines.map((line) => `${line.replace(/\p{Cc}/gu, " ")}\n`).join("");
}

/**
 * The log on disk, which only one process writes. Each write goes straight to the file, so the last lines
 * before a crash are there. At `maxBytes` the file becomes `inkling.1.log`, and `kept` old ones
 * stay. The app runs the same when the log cannot be written.
 */
export function openLogFile({
  directory,
  maxBytes = 2 * 1024 * 1024,
  kept = 2,
}: {
  directory: string;
  maxBytes?: number;
  kept?: number;
}) {
  const path = join(directory, "inkling.log");
  const old = (index: number) => join(directory, `inkling.${index}.log`);
  let file: number | undefined;
  let size = 0;

  const open = () => {
    file = openSync(path, "a", 0o600);
    size = fstatSync(file).size;
  };
  const rotate = () => {
    if (file !== undefined) closeSync(file);
    file = undefined;
    try {
      rmSync(old(kept), { force: true });
      for (let index = kept - 1; index >= 1; index--) {
        try {
          renameSync(old(index), old(index + 1));
        } catch {
          // That one was never written.
        }
      }
      renameSync(path, old(1));
    } catch {
      // Another program holds the file on Windows; start it over so it still cannot grow.
      closeSync(openSync(path, "w", 0o600));
    }
    open();
  };

  return {
    directory,
    /** The files that may exist, oldest first. */
    paths: [...Array.from({ length: kept }, (_, index) => old(kept - index)), path],
    write(text: string) {
      try {
        if (file === undefined) {
          mkdirSync(directory, { recursive: true });
          open();
        }
        if (size > 0 && size + Buffer.byteLength(text) > maxBytes) rotate();
        size += writeSync(file!, text);
      } catch {
        // A full disk or a folder that cannot be written must not stop the app.
      }
    },
    close() {
      if (file !== undefined) closeSync(file);
      file = undefined;
    },
  };
}

const lastWords = 16 * 1024;

/**
 * False when the log ends without its last run closing: a crash, a forced quit, a power cut or the
 * computer shutting down on it. Read it before this run writes. Null when there is no last run.
 */
export function lastRunClosed(directory: string) {
  let file: number | undefined;
  try {
    file = openSync(join(directory, "inkling.log"), "r");
    const { size } = fstatSync(file);
    if (size === 0) return null;
    const end = Buffer.alloc(Math.min(size, lastWords));
    readSync(file, end, 0, end.length, size - end.length);
    const text = end.toString("utf8");
    const started = text.lastIndexOf("  inkling started  ");
    return text.lastIndexOf("  inkling closed  ") > started;
  } catch {
    return null;
  } finally {
    if (file !== undefined) closeSync(file);
  }
}

// A loop that fails on every turn must not push everything else out of the log.
const recordsPerMinute = 300;

/** The log as its owner writes it: records from every process, each source held to a rate. */
export function openLog({
  directory,
  echo,
}: {
  directory: string;
  /** Also gets each line, for a terminal. */
  echo?: (text: string) => void;
}) {
  const file = openLogFile({ directory });
  const recent = new Map<LogSource, { since: number; count: number }>();
  const write = (source: LogSource, record: LogRecord) => {
    const now = Date.now();
    let window = recent.get(source);
    if (!window || now - window.since >= 60_000) {
      const skipped = (window?.count ?? 0) - recordsPerMinute;
      recent.set(source, (window = { since: now, count: 0 }));
      if (skipped > 0) write(source, { level: "warn", event: "skipped", fields: { skipped } });
    }
    if (++window.count > recordsPerMinute) return;
    const text = formatRecord(source, record, new Date(record.time ?? now));
    file.write(text);
    echo?.(text);
  };
  return { directory, paths: file.paths, write };
}

/** Reads what a process prints: its log records apart from everything else. */
export function readOutput(
  streams: (Readable | null)[],
  { onRecord, onLine }: { onRecord: (record: LogRecord) => void; onLine: (line: string) => void },
) {
  for (const stream of streams) {
    if (!stream) continue;
    stream.on("error", () => {});
    createInterface({ input: stream }).on("line", (line) => {
      const record = parseLogLine(line);
      if (record) onRecord(record);
      else onLine(line);
    });
  }
}
