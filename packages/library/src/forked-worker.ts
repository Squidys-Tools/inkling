import { ipcPort } from "@inkling/rpc-electron/ipc-port";
import { launchStep, log } from "@inkling/rpc-electron/log";
import { readOutput } from "@inkling/rpc-electron/log-file";
import type { LogRecord } from "@inkling/rpc-electron/log";
import type { Port } from "@inkling/rpc-electron/server";
import { supervise } from "@inkling/rpc-electron/supervise";
import { fork } from "node:child_process";

/**
 * Runs the worker process as a forked child of the process that owns the library,
 * with the worker RPC on its IPC channel, under the same restart policy as an
 * Electron utility process.
 */
export function superviseForkedWorker({
  entry,
  args,
  env,
  offer,
  onRecord,
}: {
  entry: string;
  args: string[];
  env: NodeJS.ProcessEnv;
  /** Gets the library's port to each new worker. */
  offer: (port: Port) => void;
  onRecord: (record: LogRecord) => void;
}) {
  return supervise({
    spawn: () => {
      const child = fork(entry, args, {
        env,
        // The parent's own flags, such as the `-e` that started it, are not the worker's.
        execArgv: [],
        stdio: ["ignore", "ignore", "pipe", "ipc"],
        // Advanced serialization keeps bytes as bytes across the channel.
        serialization: "advanced",
      });
      // A send racing the worker's death reports here; without a listener it would crash the library.
      child.on("error", (cause) => log("error", "the worker's channel failed", {}, cause));
      child.once("spawn", () => launchStep("worker process started", { pid: child.pid }));
      child.once("exit", (code, signal) => {
        // A killed process has no exit code, only the signal that ended it.
        if (code !== 0) log("error", "worker process stopped", { code: code ?? signal ?? 1 });
      });
      readOutput([child.stderr], {
        onRecord,
        onLine: (line) => process.stderr.write(`${line}\n`),
      });
      offer(ipcPort(child));
      return {
        postMessage: (message: unknown) => {
          if (child.connected) child.send(message as object);
        },
        on: (event: "message", listener: (message: unknown) => void) => child.on(event, listener),
        once: (event: "exit", listener: (code: number) => void) =>
          child.once(event, (code) => listener(code ?? 1)),
        kill: () => child.kill(),
      };
    },
    onRestart: () => {},
    onGiveUp: (code) =>
      log("error", "the worker keeps stopping; background jobs wait until inkling starts again", {
        code,
      }),
  });
}
