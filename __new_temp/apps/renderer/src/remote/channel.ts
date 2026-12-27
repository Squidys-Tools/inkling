/** The part of RTCDataChannel the bridge uses, so tests can stand one in. */
export type Channel = {
  readonly readyState: RTCDataChannelState;
  readonly bufferedAmount: number;
  bufferedAmountLowThreshold: number;
  binaryType: BinaryType;
  send(data: string | ArrayBuffer): void;
  close(): void;
  addEventListener(
    type: "open" | "close" | "error" | "bufferedamountlow",
    listener: () => void,
  ): void;
  addEventListener(type: "message", listener: (event: { data: unknown }) => void): void;
  removeEventListener(type: "bufferedamountlow", listener: () => void): void;
};

// Chromium accepts 256 KB messages and fails a send that fills its 16 MB buffer, so
// large messages go in pieces, and pieces wait while the buffer holds a few.
export const chunkBytes = 64 * 1024;
/** The largest RPC message either end reassembles: web access's own WebSocket frame limit. */
export const maxRemoteMessageBytes = 80 * 1024 * 1024;
const highWater = 1024 * 1024;

/**
 * Sends in order without overfilling the channel's buffer. `drained` settles once
 * everything queued so far has left this end.
 */
export function createSender(channel: Channel) {
  const queue: Array<string | ArrayBuffer> = [];
  const idle: Array<() => void> = [];
  channel.bufferedAmountLowThreshold = highWater / 4;
  let waiting = false;
  const pump = () => {
    if (waiting) channel.removeEventListener("bufferedamountlow", pump);
    waiting = false;
    while (queue.length > 0 && channel.readyState === "open") {
      if (channel.bufferedAmount >= highWater) {
        waiting = true;
        channel.addEventListener("bufferedamountlow", pump);
        return;
      }
      channel.send(queue.shift() as string | ArrayBuffer);
    }
    if (queue.length === 0) for (const resolve of idle.splice(0)) resolve();
  };
  // Nothing queued will leave a closed channel; waiters settle and check `readyState`.
  channel.addEventListener("close", () => {
    queue.length = 0;
    pump();
  });
  return {
    send(data: string | ArrayBuffer) {
      if (channel.readyState === "closing" || channel.readyState === "closed") return;
      queue.push(data);
      if (!waiting) pump();
    },
    drained: () =>
      new Promise<void>((resolve) => {
        if (queue.length === 0) resolve();
        else idle.push(resolve);
      }),
  };
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** One text message as pieces: each starts with 1 when more follow and 0 on the last. */
export function chunkText(text: string) {
  const bytes = encoder.encode(text);
  const pieces: ArrayBuffer[] = [];
  for (let at = 0; at === 0 || at < bytes.length; at += chunkBytes - 1) {
    const end = Math.min(bytes.length, at + chunkBytes - 1);
    const piece = new Uint8Array(1 + end - at);
    piece[0] = end < bytes.length ? 1 : 0;
    piece.set(bytes.subarray(at, end), 1);
    pieces.push(piece.buffer);
  }
  return pieces;
}

/** Joins pieces from `chunkText` back into whole messages, or null on anything else. */
export function createReassembler(maxBytes: number) {
  let parts: Uint8Array[] = [];
  let length = 0;
  return (data: unknown): string | null | undefined => {
    if (!(data instanceof ArrayBuffer) || data.byteLength === 0) return null;
    const piece = new Uint8Array(data);
    length += piece.length - 1;
    if (length > maxBytes) return null;
    parts.push(piece.subarray(1));
    if (piece[0] === 1) return undefined;
    const whole = new Uint8Array(length);
    let at = 0;
    for (const part of parts) {
      whole.set(part, at);
      at += part.length;
    }
    parts = [];
    length = 0;
    return decoder.decode(whole);
  };
}

const readyStates = { connecting: 0, open: 1, closing: 2, closed: 3 } as const;

/**
 * A data channel that looks like a WebSocket to Effect's socket: whole text messages
 * each way, numbered ready states, and a channel that breaks on anything malformed.
 */
export function channelSocket(channel: Channel, maxBytes: number) {
  channel.binaryType = "arraybuffer";
  const sender = createSender(channel);
  const reassemble = createReassembler(maxBytes);
  type Listener = (event: never) => void;
  const listeners = new Map<string, Map<Listener, { once: boolean }>>();
  const emit = (type: string, event: unknown) => {
    const set = listeners.get(type);
    for (const [listener, { once }] of set ?? []) {
      if (once) set?.delete(listener);
      (listener as (event: unknown) => void)(event);
    }
  };
  channel.addEventListener("message", ({ data }) => {
    const text = reassemble(data);
    if (text === null) return channel.close();
    if (text !== undefined) emit("message", { data: text });
  });
  for (const type of ["open", "close", "error"] as const)
    channel.addEventListener(type, () => emit(type, type === "close" ? { code: 1006 } : {}));
  return {
    get readyState() {
      return readyStates[channel.readyState];
    },
    addEventListener(type: string, listener: Listener, options?: { once?: boolean }) {
      const set = listeners.get(type) ?? new Map();
      listeners.set(type, set);
      set.set(listener, { once: options?.once === true });
    },
    removeEventListener(type: string, listener: Listener) {
      listeners.get(type)?.delete(listener);
    },
    send(data: string | Uint8Array) {
      for (const piece of chunkText(typeof data === "string" ? data : decoder.decode(data)))
        sender.send(piece);
    },
    close() {
      void sender.drained().then(() => channel.close());
    },
  };
}
