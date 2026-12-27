import { describe, expect, it } from "bun:test";
import { parseAssetRequest, requestAsset, serveAsset } from "./assetChannel.ts";
import type { Channel } from "./channel.ts";

/** Two ends of one data channel: what either sends, the other receives, in order. */
type End = Channel & {
  readyState: RTCDataChannelState;
  other?: End;
  fire(type: string, data?: unknown): void;
};

function channelPair() {
  const make = (): End => {
    const listeners = new Map<string, Set<(event: { data: unknown }) => void>>();
    return {
      readyState: "open" as RTCDataChannelState,
      bufferedAmount: 0,
      bufferedAmountLowThreshold: 0,
      binaryType: "blob" as BinaryType,
      send(data: string | ArrayBuffer) {
        queueMicrotask(() => this.other?.fire("message", data));
      },
      close() {
        if (this.readyState === "closed") return;
        this.readyState = "closed";
        this.fire("close");
        this.other?.close();
      },
      addEventListener(type: string, listener: (event: { data: unknown }) => void) {
        listeners.set(type, (listeners.get(type) ?? new Set()).add(listener));
      },
      removeEventListener(type: string, listener: () => void) {
        listeners.get(type)?.delete(listener);
      },
      fire(type: string, data?: unknown) {
        for (const listener of listeners.get(type) ?? []) listener({ data });
      },
    };
  };
  const browser = make();
  const computer = make();
  browser.other = computer;
  computer.other = browser;
  return {
    browser,
    computer,
    open: () => browser.fire("open"),
  };
}

describe("parseAssetRequest", () => {
  it.each([
    [
      { path: "items/a/b.png", range: null },
      { path: "items/a/b.png", range: null },
    ],
    [
      { path: "items/a/b%20c.png", range: "bytes=0-" },
      { path: "items/a/b%20c.png", range: "bytes=0-" },
    ],
    [{ path: "items/../../secret", range: null }, null],
    [{ path: "items/%2e%2e/%2e%2e/secret", range: null }, null],
    [{ path: "items/a.png?x=1", range: null }, null],
    [{ path: "items/a.png", range: "bytes=0-; evil" }, null],
    [{ path: 1, range: null }, null],
  ])("reads %j", (request, expected) => {
    expect(parseAssetRequest(JSON.stringify(request))).toEqual(expected);
  });
});

describe("asset channels", () => {
  it("streams the computer's response, range and all, to the browser", async () => {
    const { browser, computer, open } = channelPair();
    const body = new Uint8Array(200_000).map((_, index) => index % 251);
    const asked: Array<{ url: string; range: string | null }> = [];
    void serveAsset(computer, (async (url: string, init?: RequestInit) => {
      asked.push({ url, range: new Headers(init?.headers).get("range") });
      return new Response(body, {
        status: 206,
        headers: {
          "content-type": "image/png",
          "content-range": "bytes 0-199999/400000",
          "x-other": "dropped",
        },
      });
    }) as typeof fetch);
    const response = requestAsset(browser, { path: "items/a/b.png", range: "bytes=0-199999" });
    open();
    const { head, body: stream } = await response;
    expect(head).toEqual({
      status: 206,
      headers: { "content-type": "image/png", "content-range": "bytes 0-199999/400000" },
    });
    expect(new Uint8Array(await new Response(stream).arrayBuffer())).toEqual(body);
    expect(asked).toEqual([{ url: "/library-assets/items/a/b.png", range: "bytes=0-199999" }]);
  });

  it("answers 400 without fetching when the path leaves the assets", async () => {
    const { browser, computer, open } = channelPair();
    let fetched = false;
    void serveAsset(computer, (async () => {
      fetched = true;
      return new Response("secret");
    }) as unknown as typeof fetch);
    const response = requestAsset(browser, { path: "../library.db", range: null });
    open();
    expect((await response).head.status).toBe(400);
    expect(fetched).toBe(false);
  });
});
