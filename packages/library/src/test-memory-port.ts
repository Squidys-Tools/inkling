import type { Port } from "@inkling/rpc-electron/server";
import { EventEmitter } from "node:events";

/** Two ports joined in memory, for a test's client and the server it starts. */
export class MemoryPort implements Port {
  private readonly events = new EventEmitter();
  private pending: unknown[] | undefined = [];
  private open = true;
  private peer!: MemoryPort;

  static pair() {
    const first = new MemoryPort();
    const second = new MemoryPort();
    first.peer = second;
    second.peer = first;
    return [first, second] as const;
  }

  postMessage(message: unknown) {
    this.peer.receive(message);
  }

  private receive(message: unknown) {
    if (!this.open) return;
    if (this.pending) {
      this.pending.push(message);
      return;
    }
    queueMicrotask(() => {
      if (this.open) this.events.emit("message", { data: message });
    });
  }

  on(event: "message", listener: (event: { data: unknown }) => void): unknown;
  on(event: "close", listener: () => void): unknown;
  on(event: "message" | "close", listener: (event: { data: unknown }) => void) {
    return this.events.on(event, listener);
  }

  off(event: "message", listener: (event: { data: unknown }) => void): unknown;
  off(event: "close", listener: () => void): unknown;
  off(event: "message" | "close", listener: (event: { data: unknown }) => void) {
    return this.events.off(event, listener);
  }

  start() {
    const pending = this.pending ?? [];
    this.pending = undefined;
    for (const message of pending) this.receive(message);
  }

  close() {
    if (!this.open) return;
    this.open = false;
    queueMicrotask(() => this.events.emit("close"));
  }
}
