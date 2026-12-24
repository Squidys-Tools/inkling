import { EventEmitter } from "node:events";
import type { Socket } from "node:net";
import type { Port } from "./server.ts";

const headerBytes = 4;
// A 50 MB capture is the largest thing that crosses; this only refuses nonsense.
const maxFrameBytes = 256 * 1024 * 1024;
// All a peer that has proved nothing yet needs to say.
const maxHandshakeBytes = 64 * 1024;

export type SocketPort = Port & {
  /** The next message, read before `start`. Rejects if the socket closes first. */
  receive(): Promise<unknown>;
  /**
   * The peer has proved who it is, so it may send large messages. One can arrive
   * before `start`, while a library is still opening.
   */
  trust(): void;
};

/**
 * Ends each connection and settles once the other ends have closed too, or after
 * `waitMillis` for one that hangs. A process that exits sooner can lose what it
 * just sent: a reply written to a process that has gone fails, and the failure
 * throws away whatever its reader had not read yet.
 */
export async function hangUp(sockets: Iterable<Socket>, waitMillis: number) {
  const closed = Array.from(sockets, (socket) => {
    const gone = new Promise<void>((resolve) => socket.once("close", () => resolve()));
    socket.end();
    return gone;
  });
  await Promise.race([
    Promise.all(closed),
    new Promise<void>((resolve) => setTimeout(resolve, waitMillis).unref()),
  ]);
}

/**
 * A `Port` over a local socket, so two processes that did not start each other can
 * speak the same RPC as Electron message ports. Each message is a length (four
 * bytes, little endian) and that much JSON, so an end need not be JavaScript.
 * Effect's RPC is already JSON on a port; other messages carry bytes as base64.
 */
export function socketPort(socket: Socket): SocketPort {
  const events = new EventEmitter();
  const queued: unknown[] = [];
  let waiting: ReturnType<typeof Promise.withResolvers<unknown>> | undefined;
  let started = false;
  let trusted = false;
  let open = !socket.destroyed;
  let chunks: Buffer[] = [];
  let buffered = 0;

  const deliver = (data: unknown) => {
    if (started) return void events.emit("message", { data });
    if (!waiting) return void queued.push(data);
    waiting.resolve(data);
    waiting = undefined;
  };

  socket.on("data", (chunk: Buffer) => {
    chunks.push(chunk);
    buffered += chunk.length;
    while (buffered >= headerBytes && !socket.destroyed) {
      if (chunks[0].length < headerBytes) chunks = [Buffer.concat(chunks)];
      const length = chunks[0].readUInt32LE(0);
      if (length > (trusted ? maxFrameBytes : maxHandshakeBytes)) return void socket.destroy();
      if (buffered < headerBytes + length) return;
      // Joined only once a whole frame is here, so a large one is not copied per chunk.
      const all = chunks.length === 1 ? chunks[0] : Buffer.concat(chunks);
      chunks = [all.subarray(headerBytes + length)];
      buffered -= headerBytes + length;
      let data: unknown;
      try {
        data = JSON.parse(all.toString("utf8", headerBytes, headerBytes + length));
      } catch {
        return void socket.destroy();
      }
      deliver(data);
    }
  });
  // The reason arrives as `close`, which follows.
  socket.on("error", () => {});
  socket.on("close", () => {
    open = false;
    waiting?.reject(new Error("the connection closed"));
    waiting = undefined;
    if (started) events.emit("close");
  });

  return {
    postMessage(data) {
      if (!open) return;
      const body = Buffer.from(JSON.stringify(data));
      const header = Buffer.allocUnsafe(headerBytes);
      header.writeUInt32LE(body.length);
      socket.cork();
      socket.write(header);
      socket.write(body);
      socket.uncork();
    },
    on: (event: string, listener: (event: { data: unknown }) => void) => events.on(event, listener),
    off: (event: string, listener: (event: { data: unknown }) => void) =>
      events.off(event, listener),
    receive() {
      if (queued.length > 0) return Promise.resolve(queued.shift());
      if (!open) return Promise.reject(new Error("the connection closed"));
      waiting = Promise.withResolvers<unknown>();
      return waiting.promise;
    },
    trust() {
      trusted = true;
    },
    start() {
      if (started) return;
      started = true;
      for (const data of queued.splice(0)) events.emit("message", { data });
      if (!open) events.emit("close");
    },
    close() {
      if (!open) return;
      open = false;
      // A hung peer never ends its side, which would leave `close` unheard.
      socket.destroySoon();
    },
  };
}
