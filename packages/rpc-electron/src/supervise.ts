const restartWindowMillis = 60_000;
const maxRestartsPerWindow = 3;
const shutdownTimeoutMillis = 10_000;

/** What the supervisor needs from a running child: an Electron utility process or a forked one. */
export type SupervisedChild<Transfer> = {
  postMessage(message: unknown, transfer?: Transfer[]): void;
  on(event: "message", listener: (message: unknown) => void): unknown;
  once(event: "exit", listener: (code: number) => void): unknown;
  kill(): unknown;
};

/**
 * Runs a child process and starts it again when it crashes, until it crashes
 * more than three times in a minute. A restarted process has none of the old
 * one's ports, so `onRestart` is where callers hand it new ones.
 */
export function supervise<Transfer>({
  spawn,
  onRestart,
  onGiveUp,
}: {
  spawn: () => SupervisedChild<Transfer>;
  onRestart: () => void;
  onGiveUp: (code: number) => void;
}) {
  const restarts: number[] = [];
  let child: SupervisedChild<Transfer>;
  let running = false;
  let stopping: Promise<void> | undefined;
  let recycling = false;
  type Listener = (message: unknown, reply: (answer: unknown) => void) => void;
  const listeners: Listener[] = [];
  // A reply reaches only the process that asked: once it exits, a restarted one
  // must not receive an answer to a request it never made.
  const listen = (sender: SupervisedChild<Transfer>, listener: Listener) =>
    sender.on("message", (message) =>
      listener(message, (answer) => {
        if (running && child === sender) sender.postMessage(answer);
      }),
    );

  const start = () => {
    child = spawn();
    for (const listener of listeners) listen(child, listener);
    running = true;
    child.once("exit", (code) => {
      running = false;
      if (stopping) return;
      // Asked for, so it spends none of the crash budget.
      if (recycling) {
        recycling = false;
        start();
        return onRestart();
      }
      const now = Date.now();
      restarts.push(now);
      while (restarts[0] < now - restartWindowMillis) restarts.shift();
      if (restarts.length > maxRestartsPerWindow) return onGiveUp(code);
      start();
      onRestart();
    });
  };
  start();

  return {
    /** Runs `listener` for each message from the current process and every later one. */
    onMessage(listener: Listener) {
      listeners.push(listener);
      listen(child, listener);
    },
    postMessage(message: unknown, transfer?: Transfer[]) {
      if (running) child.postMessage(message, transfer);
    },
    /** Replaces the child with a fresh one, to give back what it holds. */
    recycle() {
      if (!running || stopping || recycling) return;
      recycling = true;
      const leaving = child;
      const timer = setTimeout(() => leaving.kill(), shutdownTimeoutMillis);
      leaving.once("exit", () => clearTimeout(timer));
      leaving.postMessage({ type: "shutdown" });
    },
    /** Force-kills the current child and never restarts it, for a deliberate hard exit. */
    kill() {
      stopping ??= Promise.resolve();
      if (running) child.kill();
    },
    /** Asks the process to finish cleanly, then waits for it, killing it after ten seconds. */
    stop() {
      stopping ??= running
        ? new Promise<void>((resolve) => {
            const timer = setTimeout(() => child.kill(), shutdownTimeoutMillis);
            child.once("exit", () => {
              clearTimeout(timer);
              resolve();
            });
            child.postMessage({ type: "shutdown" });
          })
        : Promise.resolve();
      return stopping;
    },
  };
}
