import { expect, test } from "bun:test";
import { type LogRecord, sendLogTo } from "@inkling/rpc-electron/log";
import { Effect } from "effect";
import { layerRequestLog, requestFailure, RequestLog } from "./request-log.ts";

async function logged(effect: Effect.Effect<unknown, unknown>, slowMillis?: number) {
  const records: LogRecord[] = [];
  sendLogTo((record) => records.push(record), Date.now());
  const options = { rpc: { _tag: "search" }, payload: { query: "a private search" } };
  await Effect.runPromiseExit(
    RequestLog.use((middleware) => middleware(effect as never, options as never)).pipe(
      Effect.scoped,
      Effect.provide(layerRequestLog({ slowMillis })),
    ),
  );
  return records;
}

test("a failed request is logged by its name and the error behind it, never what it asked", async () => {
  const cause = Object.assign(new Error('fts5: syntax error near "private"'), { code: "ERR_SQL" });
  const records = await logged(Effect.fail(requestFailure(cause)));
  expect(records).toHaveLength(1);
  expect(records[0]).toMatchObject({
    level: "warn",
    event: "a request failed",
    fields: { request: "search" },
    error: { name: "Error", code: "ERR_SQL" },
  });
  expect(JSON.stringify(records)).not.toContain("private");
});

test("a request is worth a line only when it is slow, or fails for a reason of its own", async () => {
  expect(await logged(Effect.succeed([]))).toEqual([]);
  expect(await logged(Effect.interrupt)).toEqual([]);
  const [slow] = await logged(Effect.succeed([]), 0);
  expect(slow).toMatchObject({ event: "slow request", fields: { request: "search" } });
});
