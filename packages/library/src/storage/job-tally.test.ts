import { expect, test } from "bun:test";
import { sendLogTo, type LogRecord } from "@inkling/rpc-electron/log";
import { createJobTally } from "./job-tally.ts";

test("a stretch of background jobs is one line, and a postponed job is not in it", async () => {
  const records: LogRecord[] = [];
  sendLogTo((record) => records.push(record), Date.now());
  const tally = createJobTally({ quiet: 5 });
  const first = tally.start("ocr_image");
  const second = tally.start("image_thumbnail");
  tally.start("generate_embedding")();
  second("failed");
  // Still running, so the stretch goes on.
  await Bun.sleep(20);
  expect(records).toEqual([]);
  first("done");
  await Bun.sleep(20);
  expect(records).toHaveLength(1);
  expect(records[0]).toMatchObject({
    level: "info",
    event: "background jobs finished",
    fields: { done: 1, failed: 1, slowest: "ocr_image" },
  });

  tally.start("ocr_image")();
  await Bun.sleep(20);
  expect(records).toHaveLength(1);
});
