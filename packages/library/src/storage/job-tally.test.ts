import { expect, test } from "bun:test";
import { type LogRecord, sendLogTo } from "@inkling/rpc-electron/log";
import { createJobTally } from "./job-tally.ts";

test("a stretch of background jobs is one line, and a postponed job is not in it", () => {
  const records: LogRecord[] = [];
  sendLogTo((record) => records.push(record), Date.now());
  let quiet: (() => void) | undefined;
  const tally = createJobTally({
    whenQuiet: (report) => {
      quiet = report;
      return () => {
        quiet = undefined;
      };
    },
  });
  const first = tally.start("ocr_image");
  const second = tally.start("image_thumbnail");
  tally.start("generate_embedding")();
  second("failed");
  // One is still running, so the stretch goes on.
  expect(quiet).toBeUndefined();
  first("done");
  expect(quiet).toBeDefined();
  // Work that starts before it is quiet joins the same stretch.
  tally.start("ocr_image")("done");
  expect(records).toEqual([]);
  quiet?.();
  expect(records).toHaveLength(1);
  expect(records[0]).toMatchObject({
    level: "info",
    event: "background jobs finished",
    fields: { done: 2, failed: 1 },
  });

  quiet = undefined;
  tally.start("ocr_image")();
  expect(quiet).toBeUndefined();
});
