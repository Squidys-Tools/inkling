import type { LibraryCannotOpen } from "@inkling/contracts";
import { launchStep, log, logUncaughtErrors } from "@inkling/rpc-electron/log";
import { layerLog } from "@inkling/rpc-electron/logger";
import { latestPort, layerProtocol, queuedPorts } from "@inkling/rpc-electron/server";
import { watchStalls } from "@inkling/rpc-electron/stalls";
import { Cause, Effect, Exit, Fiber, Layer } from "effect";
import { makeLibraryServer } from "./library-server.ts";
import { errorMessage } from "./storage/errors.ts";

// The desktop's library process. Main starts it with the library directory and
// app version and hands it one port per client.
logUncaughtErrors();
watchStalls();
launchStep("library code loaded");
const flag = (name: string) => {
  const index = process.argv.indexOf(name);
  const value = index < 0 ? undefined : process.argv[index + 1];
  if (!value) throw new Error(`${name} is required`);
  return value;
};

// Main sends the worker's port and each client's as soon as both processes run,
// before the server listens, and parentPort drops a message nobody hears: both wait here.
const worker = latestPort();
const clients = queuedPorts();
process.parentPort.on("message", ({ data, ports }) => {
  const type = (data as { type?: unknown } | null)?.type;
  if (type === "worker") for (const port of ports) worker.offer(port);
  if (type === "connect") for (const port of ports) clients.offer(port);
});

const { server } = await makeLibraryServer({
  libraryDirectory: flag("--library-directory"),
  appVersion: flag("--app-version"),
  rendererDirectory: flag("--renderer-directory"),
  workerPorts: worker.source,
  desktopProtocol: layerProtocol(clients.source),
});

const launched: Effect.Effect<never, unknown> = Layer.launch(server);
const fiber = Effect.runFork(launched.pipe(Effect.provide(layerLog)));
let stopping = false;
// A library that fails to open, such as one from a newer schema, leaves this
// process idle rather than crashing, so main shows why instead of restarting it.
// A failed cleanup on quit is not one: the user already asked to stop.
fiber.addObserver((exit) => {
  if (stopping || Exit.isSuccess(exit)) return;
  log("error", "the library stopped", {}, Cause.squash(exit.cause));
  const report: LibraryCannotOpen = {
    type: "cannot-open",
    message: errorMessage(Cause.squash(exit.cause)),
  };
  process.parentPort.postMessage(report);
});

// Main asks for a clean stop on quit: interrupting the server hands running
// jobs back and closes the database before the process exits.
process.parentPort.on("message", ({ data }) => {
  if ((data as { type?: unknown } | null)?.type !== "shutdown") return;
  stopping = true;
  Effect.runFork(Fiber.interrupt(fiber)).addObserver(() => process.exit(0));
});
