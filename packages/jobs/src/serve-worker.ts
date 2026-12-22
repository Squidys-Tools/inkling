import { WorkerRpcs } from "@inkling/contracts/jobs";
import { ipcPort } from "@inkling/rpc-electron/ipc-port";
import { logUncaughtErrors } from "@inkling/rpc-electron/log";
import { layerLog } from "@inkling/rpc-electron/logger";
import { layerProtocol } from "@inkling/rpc-electron/server";
import { watchStalls } from "@inkling/rpc-electron/stalls";
import { Effect, Fiber, Layer } from "effect";
import { RpcServer } from "effect/rpc";
import { workerHandlersLayer } from "./handlers.ts";

// The worker for a self-hosted library: the same handlers as `process.ts`, forked
// by `@inkling/library/serve` with the library on the other end of its IPC channel.
// No shell thumbnailer runs without Electron, so posters come from the local decoder.
logUncaughtErrors();
watchStalls();
const index = process.argv.indexOf("--model-cache-directory");
const modelCacheDirectory = index < 0 ? undefined : process.argv[index + 1];
if (!modelCacheDirectory) throw new Error("--model-cache-directory is required");

const server = RpcServer.layer(WorkerRpcs).pipe(
  Layer.provide(workerHandlersLayer({ modelCacheDirectory })),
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
  if ((message as { type?: unknown } | null)?.type === "shutdown") stop();
});
// The library went away without asking: nothing is left to answer.
process.on("disconnect", stop);
// Ctrl+C reaches the whole process group. The library stops first and then shuts this down,
// so its running jobs are handed back instead of failing.
process.on("SIGINT", () => {});
