import { describe, expect, test } from "bun:test";
import { clampQueryLimit, createConnectLibraryClient } from "./connection.ts";

describe("ConnectRPC library connection", () => {
  test("clamps negative, zero, and non-finite limits safely", () => {
    expect(clampQueryLimit(-10)).toBe(0);
    expect(clampQueryLimit(0)).toBe(0);
    expect(clampQueryLimit(Number.NaN)).toBe(0);
    expect(clampQueryLimit(Number.POSITIVE_INFINITY)).toBe(0);
    expect(clampQueryLimit(12.9)).toBe(12);
  });

  test("guards limit <= 0 without issuing RPC calls and preserves search query strings", async () => {
    const calls: Array<{ url: string; body: string }> = [];
    const mockFetch: typeof globalThis.fetch = (async (input, init) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      const body = typeof init?.body === "string" ? init.body : init?.body instanceof Uint8Array ? new TextDecoder().decode(init.body) : "";
      calls.push({ url, body });
      return new Response(JSON.stringify({ cards: [] }), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    }) as typeof globalThis.fetch;

    const client = createConnectLibraryClient("http://127.0.0.1:41930/", "tok", true, {
      fetch: mockFetch,
      useBinaryFormat: false,
    });

    expect(await client.cards({ scope: { _tag: "Active" }, cursor: null, limit: -1 })).toEqual({
      cards: [],
      next: null,
      total: 0,
    });
    expect(await client.search({ query: "rust", limit: 0 })).toEqual([]);
    expect(await client.similar({ id: "id-1", by: "text", limit: -5 })).toEqual([]);
    expect(await client.shuffle({ limit: 0 })).toEqual([]);
    expect(calls.length).toBe(0);

    const exactQuery = 'author:"Jane Doe" ?a=1&b=2 #notes';
    await client.search({ query: exactQuery, limit: 15.8 });
    expect(calls.length).toBe(1);
    const parsed = JSON.parse(calls[0]!.body) as { query: string; limit: number };
    expect(parsed.query).toBe(exactQuery);
    expect(parsed.limit).toBe(15);
  });

  test("aborts watchChanges AbortController cleanly on unsubscribe", async () => {
    let seenSignal: AbortSignal | undefined;
    const mockFetch: typeof globalThis.fetch = (async (_input, init) => {
      seenSignal = init?.signal ?? undefined;
      return await new Promise<Response>((_resolve, reject) => {
        init?.signal?.addEventListener("abort", () => reject(new DOMException("Aborted", "AbortError")));
      });
    }) as typeof globalThis.fetch;

    const client = createConnectLibraryClient("http://127.0.0.1:41930", "tok", true, {
      fetch: mockFetch,
      useBinaryFormat: false,
    });

    const unsubscribe = client.changes(() => {});
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(seenSignal).toBeDefined();
    expect(seenSignal?.aborted).toBe(false);

    unsubscribe();
    expect(seenSignal?.aborted).toBe(true);
    expect(() => unsubscribe()).not.toThrow();
  });
});
