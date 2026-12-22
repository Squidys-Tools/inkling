import { afterEach, expect, mock, test } from "bun:test";

let stored: Record<string, unknown> = {};
mock.module("webextension-polyfill", () => ({
  default: {
    storage: {
      local: {
        get: async () => stored,
        set: async (values: Record<string, unknown>) => {
          stored = { ...stored, ...values };
        },
      },
    },
  },
}));
const { noteFailure, sendFailures } = await import("./failures");

const originalFetch = globalThis.fetch;
afterEach(() => {
  stored = {};
  globalThis.fetch = originalFetch;
});

const answering = async () => ({ state: "connected", port: 17872, token: "t" });

test("failures wait for the app, are handed over once, and stay when it does not take them", async () => {
  const sent: string[] = [];
  let status = 404;
  globalThis.fetch = (async (_url: string, init: RequestInit) => {
    sent.push(String(init.body));
    return new Response(null, { status });
  }) as unknown as typeof fetch;

  await sendFailures(answering);
  expect(sent).toEqual([]);
  await noteFailure("rejected", 503);
  await sendFailures(async () => ({ state: "silent" }));
  expect(sent).toEqual([]);

  // An older app has no such request.
  await sendFailures(answering);
  status = 204;
  await sendFailures(answering);
  expect(sent).toHaveLength(2);
  expect(JSON.parse(sent[1])).toMatchObject({
    version: 1,
    failures: [{ reason: "rejected", status: 503 }],
  });
  await sendFailures(answering);
  expect(sent).toHaveLength(2);
});

test("only the newest failures are kept", async () => {
  for (let status = 400; status < 440; status++) await noteFailure("rejected", status);
  const kept = stored["inkling.failures"] as { status: number }[];
  expect(kept).toHaveLength(20);
  expect(kept.at(-1)?.status).toBe(439);
});
