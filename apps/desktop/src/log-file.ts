import type { LogRecord } from "@inkling/rpc-electron/log";
import { closeSync, fstatSync, mkdirSync, openSync, renameSync, rmSync, writeSync } from "node:fs";
import { join } from "node:path";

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
      name === "at" || name === "took" ? `${name}=${value}ms` : `${name}=${value}`,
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
 * The log on disk, which only main writes. Each write goes straight to the file, so the last lines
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
