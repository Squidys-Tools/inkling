import type { Port } from "@inkling/rpc-electron/server";

/**
 * Replaces the worker once it has sat idle with no app open. A worker holds the models
 * it loaded, several times what a fresh one does, and nothing is waiting on it then.
 */
export function createIdleWorker({
  away,
  waitForIdleJobs,
  recycle,
  idleMillis = 60_000,
  now = () => Date.now(),
}: {
  /** No app is connected, so no search is waiting on a warm model. */
  away: () => boolean;
  waitForIdleJobs: () => Promise<unknown>;
  recycle: () => void;
  idleMillis?: number;
  now?: () => number;
}) {
  /** When the current worker last did anything for the library, if it has. */
  let usedAt: number | undefined;
  let calls = 0;
  let checking = false;

  // The library's requests go out as `[0, request]` and their answers come back as `[1, response]`.
  const used = (message: unknown, kind: 0 | 1) => {
    if (!Array.isArray(message) || message[0] !== kind) return;
    calls += 1;
    usedAt = now();
  };
  const settled = () => away() && usedAt !== undefined && now() - usedAt >= idleMillis;

  return {
    /** The library's port to a new worker, watched for work. */
    watch(port: Port): Port {
      usedAt = undefined;
      port.on("message", ({ data }) => used(data, 1));
      return {
        postMessage(message) {
          used(message, 0);
          port.postMessage(message);
        },
        on: port.on.bind(port),
        off: port.off.bind(port),
        start: () => port.start(),
        close: () => port.close(),
      };
    },
    /** Call now and then; recycles when the worker has been quiet and no job is left. */
    async check() {
      if (checking || !settled()) return;
      checking = true;
      try {
        const before = calls;
        // A long job makes no calls while it runs, so the queue is asked too.
        await waitForIdleJobs();
        if (calls !== before || !settled()) return;
        usedAt = undefined;
        recycle();
      } finally {
        checking = false;
      }
    },
  };
}
