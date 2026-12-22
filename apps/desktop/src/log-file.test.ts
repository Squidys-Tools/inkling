import { afterEach, beforeEach, expect, test } from "bun:test";
import { mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { formatRecord, openLogFile } from "./log-file.ts";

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
