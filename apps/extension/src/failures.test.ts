import { describe, expect, mock, test } from "bun:test";
import type { FailureStorage } from "./failures.ts";

mock.module("webextension-polyfill", () => ({
  default: {
    storage: {
      local: {
        get: async () => ({}),
        set: async () => {},
        remove: async () => {},
      },
    },
  },
}));

const {
  FAILURES_KEY,
  MAX_STORED_FAILURES,
  noteFailure,
  sanitizeStoredFailures,
  sendFailures,
} = await import("./failures.ts");

function memoryStorage(initial: Record<string, unknown> = {}): {
  data: Record<string, unknown>;
  storage: FailureStorage;
} {
  const data: Record<string, unknown> = { ...initial };
  return {
    data,
    storage: {
      async get(key) {
        return key in data ? { [key]: data[key] } : {};
      },
      async set(items) {
        Object.assign(data, items);
      },
      async remove(key) {
        delete data[key];
      },
    },
  };
}

describe("extension failure ledger", () => {
  test("sanitizes corrupt entries and caps stored failures to MAX_STORED_FAILURES", () => {
    expect(sanitizeStoredFailures(null)).toEqual([]);
    expect(sanitizeStoredFailures("corrupt-string")).toEqual([]);
    expect(sanitizeStoredFailures({ bad: true })).toEqual([]);

    const mixed = [
      null,
      42,
      { reason: "bogus", at: 100 },
      { reason: "lost", at: Number.NaN },
      { reason: "refused", at: -1 },
      { reason: "rejected", status: 401, at: 1000 },
      { reason: "lost", status: -5, at: 2000 },
    ];
    expect(sanitizeStoredFailures(mixed)).toEqual([
      { reason: "rejected", status: 401, at: 1000 },
      { reason: "lost", at: 2000 },
    ]);

    const overflowing = Array.from({ length: MAX_STORED_FAILURES + 10 }, (_, idx) => ({
      reason: "lost",
      at: idx + 1,
    }));
    const capped = sanitizeStoredFailures(overflowing);
    expect(capped.length).toBe(MAX_STORED_FAILURES);
    expect(capped[0]?.at).toBe(11);
    expect(capped[capped.length - 1]?.at).toBe(MAX_STORED_FAILURES + 10);
  });

  test("recovers from corrupt local storage and enforces ledger cap in noteFailure and sendFailures", async () => {
    const { data, storage } = memoryStorage({ [FAILURES_KEY]: "not-an-array" });
    for (let i = 0; i < MAX_STORED_FAILURES + 6; i++) {
      await noteFailure("refused", 503, storage);
    }
    const stored = data[FAILURES_KEY] as unknown[];
    expect(Array.isArray(stored)).toBe(true);
    expect(stored.length).toBe(MAX_STORED_FAILURES);

    let sentCount = 0;
    await sendFailures(
      async () => ({ state: "connected", port: 41930, token: "tok" }),
      storage,
      async (_url, _token, failures) => {
        sentCount = failures.length;
      },
    );
    expect(sentCount).toBe(MAX_STORED_FAILURES);
    expect(data[FAILURES_KEY]).toBeUndefined();
  });

  test("recovers cleanly when storage.get throws on corrupt storage", async () => {
    let removed = false;
    let written: unknown;
    const throwingStorage: FailureStorage = {
      async get() {
        throw new Error("corrupt storage");
      },
      async set(items) {
        written = items[FAILURES_KEY];
      },
      async remove() {
        removed = true;
      },
    };
    await noteFailure("link-failed", undefined, throwingStorage);
    expect(removed).toBe(true);
    expect(Array.isArray(written)).toBe(true);
    expect((written as unknown[]).length).toBe(1);
  });
});
