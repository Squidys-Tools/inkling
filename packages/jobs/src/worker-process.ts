import { SHARED_MODEL_CACHE_ENVIRONMENT, WorkerRpcs } from "@inkling/contracts/jobs";
import { launchStep, log, logUncaughtErrors } from "@inkling/rpc-electron/log";
import { layerLog } from "@inkling/rpc-electron/logger";
import { layerProtocol, type Port } from "@inkling/rpc-electron/server";
import { watchStalls } from "@inkling/rpc-electron/stalls";
import { Effect, Fiber, Layer } from "effect";
import { RpcServer } from "effect/rpc";
import { workerHandlersLayer } from "./handlers.ts";
import type { ShellThumbnail } from "./video-poster.ts";

const flag = (name: string) => {
  const index = process.argv.indexOf(name);
  return index < 0 ? undefined : process.argv[index + 1];
};
export const requiredFlag = (name: string) => {
  const value = flag(name);
  if (!value) throw new Error(`${name} is required`);
  return value;
};

/**
 * Makes this process the worker: OCR, embeddings, thumbnails, PDF and URL extraction, answered
 * on `port`. Returns what finishes and exits.
 */
export function runWorker(port: Port, shell?: ShellThumbnail) {
  logUncaughtErrors();
  watchStalls();
  launchStep("worker code loaded");
  // The largest of inkling's processes once models load, so it says how much it holds.
  setInterval(
    () => log("info", "memory", { workerMB: Math.round(process.memoryUsage.rss() / 1024 ** 2) }),
    15 * 60_000,
  ).unref();
  const server = RpcServer.layer(WorkerRpcs).pipe(
    Layer.provide(
      workerHandlersLayer({
        modelCacheDirectory: requiredFlag("--model-cache-directory"),
        bundledModelDirectory: flag("--bundled-model-directory"),
        sharedModelCacheDirectory: process.env[SHARED_MODEL_CACHE_ENVIRONMENT] || undefined,
        shell,
      }),
    ),
    Layer.provide(
      layerProtocol((onPort) => {
        onPort(port);
        return () => {};
      }),
    ),
  );
  const launched: Effect.Effect<never, unknown> = Layer.launch(server);
  const fiber = Effect.runFork(launched.pipe(Effect.provide(layerLog)));
  // Ctrl+C reaches the whole process group. The library stops first and then shuts this down,
  // so its running jobs are handed back instead of failing.
  process.on("SIGINT", () => {});
  return () => void Effect.runFork(Fiber.interrupt(fiber)).addObserver(() => process.exit(0));
}
