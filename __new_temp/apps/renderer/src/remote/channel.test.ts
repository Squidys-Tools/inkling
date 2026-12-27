import { describe, expect, it } from "bun:test";
import {
  type Channel,
  channelSocket,
  chunkBytes,
  chunkText,
  createReassembler,
  createSender,
} from "./channel.ts";

function fakeChannel() {
  const listeners = new Map<string, Set<(event: { data: unknown }) => void>>();
  const sent: Array<string | ArrayBuffer> = [];
  const channel = {
    readyState: "open" as RTCDataChannelState,
    bufferedAmount: 0,
    bufferedAmountLowThreshold: 0,
    binaryType: "blob" as BinaryType,
    closed: false,
    send(data: string | ArrayBuffer) {
      sent.push(data);
      channel.bufferedAmount += typeof data === "string" ? data.length : data.byteLength;
    },
    close() {
      channel.closed = true;
    },
    addEventListener(type: string, listener: (event: { data: unknown }) => void) {
      const set = listeners.get(type) ?? new Set();
      listeners.set(type, set);
      set.add(listener);
    },
    removeEventListener(type: string, listener: () => void) {
      listeners.get(type)?.delete(listener);
    },
    fire(type: string, data?: unknown) {
      for (const listener of listeners.get(type) ?? []) listener({ data });
    },
    listenerCount: (type: string) => listeners.get(type)?.size ?? 0,
  };
  return { channel: channel satisfies Channel, sent };
}

describe("chunkText", () => {
  it.each([
    ["empty", ""],
    ["short", "hello"],
    ["exactly one piece", "a".repeat(chunkBytes - 1)],
    ["one byte over a piece", "a".repeat(chunkBytes)],
    ["multi-byte across a boundary", "é".repeat(chunkBytes)],
  ])("round-trips %s text", (_, text) => {
    const pieces = chunkText(text);
    for (const piece of pieces) expect(piece.byteLength).toBeLessThanOrEqual(chunkBytes);
    const reassemble = createReassembler(1024 * 1024);
    const results = pieces.map(reassemble);
    expect(results.slice(0, -1).every((result) => result === undefined)).toBe(true);
    expect(results.at(-1)).toBe(text);
  });

  it("rejects messages over the limit and anything that is not a piece", () => {
    const reassemble = createReassembler(10);
    expect(reassemble(chunkText("a".repeat(11))[0])).toBeNull();
    expect(createReassembler(10)("text")).toBeNull();
    expect(createReassembler(10)(new ArrayBuffer(0))).toBeNull();
  });

  it("counts the limit across pieces, not per piece", () => {
    const reassemble = createReassembler(chunkBytes);
    const [first, second, third] = chunkText("a".repeat(chunkBytes * 2));
    expect(reassemble(first)).toBeUndefined();
    expect(reassemble(second)).toBeNull();
    expect(third).toBeDefined();
  });
});

describe("createSender", () => {
  it("holds sends while the buffer is full and resumes in order on bufferedamountlow", async () => {
    const { channel, sent } = fakeChannel();
    const sender = createSender(channel);
    const big = new ArrayBuffer(1024 * 1024);
    sender.send(big);
    sender.send("second");
    sender.send("third");
    expect(sent).toEqual([big]);
    let drained = false;
    void sender.drained().then(() => {
      drained = true;
    });
    channel.bufferedAmount = 0;
    channel.fire("bufferedamountlow");
    expect(sent).toEqual([big, "second", "third"]);
    expect(channel.listenerCount("bufferedamountlow")).toBe(0);
    await sender.drained();
    expect(drained).toBe(true);
  });

  it("settles drained when the channel closes with sends still held", async () => {
    const { channel, sent } = fakeChannel();
    const sender = createSender(channel);
    sender.send(new ArrayBuffer(1024 * 1024));
    sender.send("held");
    const drained = sender.drained();
    channel.readyState = "closed";
    channel.fire("close");
    await drained;
    sender.send("after close");
    await sender.drained();
    expect(sent).toHaveLength(1);
  });
});

describe("channelSocket", () => {
  it("delivers whole messages, honors once, and reports close as 1006", () => {
    const { channel, sent } = fakeChannel();
    const socket = channelSocket(channel, 1024 * 1024);
    expect(channel.binaryType).toBe("arraybuffer");
    expect(socket.readyState).toBe(1);
    const messages: unknown[] = [];
    const closes: unknown[] = [];
    socket.addEventListener("message", (event: { data: unknown }) => messages.push(event.data));
    socket.addEventListener("close", (event: { code: number }) => closes.push(event.code), {
      once: true,
    });
    const text = "x".repeat(chunkBytes * 2);
    for (const piece of chunkText(text)) channel.fire("message", piece);
    expect(messages).toEqual([text]);
    channel.fire("close");
    channel.fire("close");
    expect(closes).toEqual([1006]);
    socket.send("hi");
    expect(sent).toHaveLength(1);
  });

  it("closes the channel on a malformed message", () => {
    const { channel } = fakeChannel();
    channelSocket(channel, 16);
    channel.fire("message", "not a piece");
    expect(channel.closed).toBe(true);
  });
});
