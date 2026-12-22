import { afterEach, beforeEach, expect, test } from "bun:test";
import { mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { formatRecord, lastRunClosed, openLog, openLogFile } from "./log-file.ts";

let root: string;
beforeEach(async () => {
  root = await mkdtemp(join(tmpdir(), "inkling-log-"));
});
afterEach(() => rm(root, { recursive: true, force: true }));

test("a record reads as one line, with its error below", () => {
  const date = new Date(2026, 11, 21, 9, 5, 7, 42);
  expect(
    formatRecord(
      "library",
      {
        level: "warn",
        event: "job failed",
        fields: { kind: "ocr", took: 12, skipped: undefined },
        error: {
          name: "WorkerError",
          message: "timed out",
          stack: ["run library.mjs:1:2"],
          cause: { name: "Error", code: "ENOENT" },
        },
      },
      date,
    ),
  ).toBe(
    [
      "2026-12-21 09:05:07.042  warn   library  job failed  kind=ocr  took=12ms",
      "    WorkerError timed out",
      "      at run library.mjs:1:2",
      "    caused by Error (ENOENT)",
      "",
    ].join("\n"),
  );
});

test("text from outside cannot start a line of its own", () => {
  const forged = formatRecord("page", { level: "info", event: "a\n2026-12-21 b" }, new Date());
  expect(forged.match(/\n/gu)).toHaveLength(1);
});

test("the log stays within its size, keeps the newest lines and continues after a restart", async () => {
  const directory = join(root, "logs");
  const options = { directory, maxBytes: 100, kept: 2 };
  const line = (index: number) => `${String(index).padStart(3, "0")} ${"x".repeat(15)}\n`;
  let log = openLogFile(options);
  for (let index = 0; index < 40; index++) {
    log.write(line(index));
    if (index === 22) {
      log.close();
      log = openLogFile(options);
    }
  }
  log.close();
  expect((await readdir(directory)).sort()).toEqual([
    "inkling.1.log",
    "inkling.2.log",
    "inkling.log",
  ]);
  const text = (await Promise.all(log.paths.map((path) => readFile(path, "utf8")))).join("");
  const kept = text
    .trimEnd()
    .split("\n")
    .map((entry) => Number(entry.slice(0, 3)));
  expect(kept).toEqual(Array.from({ length: kept.length }, (_, index) => 40 - kept.length + index));
  expect(kept.length).toBeGreaterThanOrEqual(11);
  for (const path of log.paths) expect((await readFile(path)).byteLength).toBeLessThanOrEqual(100);
});

test("a folder that cannot be made stops nothing", async () => {
  await writeFile(join(root, "taken"), "");
  const log = openLogFile({ directory: join(root, "taken", "logs") });
  expect(() => log.write("line\n")).not.toThrow();
  log.close();
});

test("the next run can tell whether the last one closed", () => {
  const directory = join(root, "logs");
  expect(lastRunClosed(directory)).toBeNull();
  const log = openLog({ directory });
  log.write("app", { level: "info", event: "inkling started", fields: { at: 1 } });
  expect(lastRunClosed(directory)).toBe(false);
  log.write("app", { level: "info", event: "inkling closed", fields: { code: 0 } });
  expect(lastRunClosed(directory)).toBe(true);
  log.write("app", { level: "info", event: "inkling started", fields: { at: 1 } });
  // A long run's start is far behind its last lines.
  for (let index = 0; index < 250; index++)
    log.write("library", { level: "info", event: `line ${index} ${"x".repeat(80)}` });
  expect(lastRunClosed(directory)).toBe(false);
});

test("a source that never stops failing cannot fill the log", async () => {
  const directory = join(root, "logs");
  const log = openLog({ directory });
  for (let index = 0; index < 1_000; index++) log.write("page", { level: "warn", event: "again" });
  log.write("app", { level: "info", event: "still here" });
  const lines = (await readFile(join(directory, "inkling.log"), "utf8")).trimEnd().split("\n");
  expect(lines).toHaveLength(301);
  expect(lines.at(-1)).toContain("still here");
});
