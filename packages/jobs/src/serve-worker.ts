import {
  type ShellThumbnailReply,
  type ShellThumbnailRequest,
  WorkerRpcs,
} from "@inkling/contracts/jobs";
import { ipcPort } from "@inkling/rpc-electron/ipc-port";
import { launchStep, log, logUncaughtErrors } from "@inkling/rpc-electron/log";
import { layerLog } from "@inkling/rpc-electron/logger";
import { layerProtocol } from "@inkling/rpc-electron/server";
import { watchStalls } from "@inkling/rpc-electron/stalls";
import { Effect, Fiber, Layer } from "effect";
import { RpcServer } from "effect/rpc";
import { randomUUID } from "node:crypto";
import { workerHandlersLayer } from "./handlers.ts";
import type { ShellThumbnail } from "./video-poster.ts";

// The worker process: OCR, embeddings, thumbnails, PDF and URL extraction, forked by the
// process that owns the library, on the other end of its IPC channel.
logUncaughtErrors();
watchStalls();
launchStep("worker code loaded");
// The largest of inkling's processes once models load, so it says how much it holds.
setInterval(
  () => log("info", "memory", { workerMB: Math.round(process.memoryUsage.rss() / 1024 ** 2) }),
  15 * 60_000,
).unref();
const flag = (name: string) => {
  const index = process.argv.indexOf(name);
  return index < 0 ? undefined : process.argv[index + 1];
};
const modelCacheDirectory = flag("--model-cache-directory");
if (!modelCacheDirectory) throw new Error("--model-cache-directory is required");

// The system thumbnailer is Electron's, so only the desktop app can lend it: the parent says
// whether to ask. Without it, posters come from the local decoder alone.
const pending = new Map<string, (png: Uint8Array | null) => void>();
const shell: ShellThumbnail | undefined = process.argv.includes("--shell-thumbnails")
  ? (path, edge) =>
      new Promise((resolve) => {
        const id = randomUUID();
        pending.set(id, resolve);
        const request: ShellThumbnailRequest = { type: "shell-thumbnail", id, path, edge };
        process.send?.(request);
      })
  : undefined;

const server = RpcServer.layer(WorkerRpcs).pipe(
  Layer.provide(
    workerHandlersLayer({
      modelCacheDirectory,
      bundledModelDirectory: flag("--bundled-model-directory"),
      shell,
    }),
  ),
  Layer.provide(
    layerProtocol((onPort) => {
      onPort(ipcPort(process));
      return () => {};
    }),
  ),
);

const launched: Effect.Effect<never, unknown> = Layer.launch(server);
const fiber = Effect.runFork(launched.pipe(Effect.provide(layerLog)));
const stop = () => Effect.runFork(Fiber.interrupt(fiber)).addObserver(() => process.exit(0));
process.on("message", (message) => {
  const type = (message as { type?: unknown } | null)?.type;
  if (type === "shell-thumbnail") {
    const reply = message as ShellThumbnailReply;
    pending.get(reply.id)?.(reply.png);
    pending.delete(reply.id);
  }
  if (type === "shutdown") stop();
});
// The library went away without asking: nothing is left to answer.
process.on("disconnect", stop);
// Ctrl+C reaches the whole process group. The library stops first and then shuts this down,
// so its running jobs are handed back instead of failing.
process.on("SIGINT", () => {});
