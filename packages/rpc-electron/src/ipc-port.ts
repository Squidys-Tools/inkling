import { EventEmitter } from "node:events";
import type { Port } from "./server.ts";

type Envelope = { type: "rpc"; data: unknown };

/** Either end of a forked child's IPC channel: the `ChildProcess`, or `process` inside it. */
type IpcChannel = Pick<NodeJS.Process, "connected"> & {
  send?: (message: Envelope) => unknown;
  on(event: "message", listener: (message: unknown) => void): unknown;
  on(event: "disconnect", listener: () => void): unknown;
  off(event: "message", listener: (message: unknown) => void): unknown;
  off(event: "disconnect", listener: () => void): unknown;
};

const isEnvelope = (message: unknown): message is Envelope =>
  (message as { type?: unknown } | null)?.type === "rpc";

/**
 * A `Port` over a forked child's IPC channel, so the worker RPC runs between
 * processes without Electron. Fork with `serialization: "advanced"` so bytes
 * stay bytes. RPC traffic travels in its own envelope, leaving the channel free
 * for control messages such as `shutdown`.
 */
export function ipcPort(channel: IpcChannel): Port {
  const events = new EventEmitter();
  // Like MessagePortMain, nothing is delivered before `start`: the other end may
  // say it is ready before this end's client listens.
  let queued: unknown[] | undefined = [];
  let open = true;
  const onMessage = (message: unknown) => {
    if (!isEnvelope(message)) return;
    if (queued) queued.push(message.data);
    else events.emit("message", { data: message.data });
  };
  let closedBeforeStart = false;
  const onDisconnect = () => {
    if (!open) return;
    open = false;
    channel.off("message", onMessage);
    channel.off("disconnect", onDisconnect);
    // Nobody listens before `start`: keep the close for then, or the client waits forever.
    if (queued) closedBeforeStart = true;
    else events.emit("close");
  };
  channel.on("message", onMessage);
  channel.on("disconnect", onDisconnect);

  return {
    postMessage(data) {
      if (open && channel.connected) channel.send?.({ type: "rpc", data } satisfies Envelope);
    },
    on: (event: string, listener: (event: { data: unknown }) => void) => events.on(event, listener),
    off: (event: string, listener: (event: { data: unknown }) => void) =>
      events.off(event, listener),
    start() {
      const pending = queued ?? [];
      queued = undefined;
      for (const data of pending) events.emit("message", { data });
      if (closedBeforeStart) events.emit("close");
    },
    // The channel belongs to the process: closing this end only stops listening.
    close() {
      if (!open) return;
      open = false;
      channel.off("message", onMessage);
      channel.off("disconnect", onDisconnect);
    },
  };
}
