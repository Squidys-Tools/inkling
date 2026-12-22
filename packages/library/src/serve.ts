import { WORKER_ENVIRONMENT } from "@inkling/contracts/jobs";
import { ipcPort } from "@inkling/rpc-electron/ipc-port";
import {
  launchStep,
  log,
  LOG_STARTED,
  logUncaughtErrors,
  sendLogTo,
} from "@inkling/rpc-electron/log";
import { lastRunClosed, openLog, readOutput } from "@inkling/rpc-electron/log-file";
import { layerLog } from "@inkling/rpc-electron/logger";
import { latestPort } from "@inkling/rpc-electron/server";
import { watchStalls } from "@inkling/rpc-electron/stalls";
import { supervise } from "@inkling/rpc-electron/supervise";
import { Cause, Effect, Exit, Fiber, Layer } from "effect";
import { fork } from "node:child_process";
import { existsSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { arch, release } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { makeLibraryServer } from "./library-server.ts";
import { errorMessage } from "./storage/errors.ts";

// A self-hosted library: the library server and its worker, without Electron,
// serving browsers only. `bun run serve -- --library-directory <dir>` runs it.
const { values } = parseArgs({
  options: {
    "library-directory": { type: "string" },
    "renderer-directory": { type: "string" },
    host: { type: "string", default: "127.0.0.1" },
    port: { type: "string" },
    "public-url": { type: "string" },
    "new-link": { type: "boolean", default: false },
  },
});

const fail = (message: string): never => {
  console.error(message);
  process.exit(1);
};
const libraryDirectory = resolve(
  values["library-directory"] ?? fail("--library-directory is required"),
);
const rendererDirectory = resolve(
  values["renderer-directory"] ?? fileURLToPath(new URL("../../../dist/renderer", import.meta.url)),
);
if (!existsSync(join(rendererDirectory, "index.html")))
  fail(`No renderer build in ${rendererDirectory}. Run \`bun run serve\`, which builds it first.`);
const port = values.port === undefined ? undefined : Number(values.port);
if (port !== undefined && !(/^\d+$/.test(values.port ?? "") && port < 65536))
  fail(`--port must be a port number, not ${values.port}`);
const publicUrl = values["public-url"];
if (publicUrl !== undefined && !/^https?:$/.test(URL.parse(publicUrl)?.protocol ?? ""))
  fail(`--public-url must be an http or https URL, not ${publicUrl}`);

const { version: appVersion } = JSON.parse(
  await readFile(new URL("../../../package.json", import.meta.url), "utf8"),
) as { version: string };

// The same log the desktop app keeps, and on the terminal too. Never the pairing link, which is a
// secret: that is printed apart from it, below.
const started = Math.round(performance.timeOrigin);
const logDirectory = join(libraryDirectory, "logs");
const closed = lastRunClosed(logDirectory);
const logFile = openLog({
  directory: logDirectory,
  echo: (text) => process.stderr.write(text),
});
sendLogTo((record) => logFile.write("library", record), started);
launchStep("inkling started", {
  version: appVersion,
  selfHosted: true,
  system: `${process.platform}-${release()}-${arch()}`,
});
if (closed === false) log("warn", "the last run ended without closing");
process.on("exit", (code) => log("info", "inkling closed", { code }));
logUncaughtErrors();
watchStalls();

const worker = latestPort();
const workerEntry = fileURLToPath(import.meta.resolve("@inkling/jobs/serve-worker"));
const workers = supervise({
  spawn: () => {
    const child = fork(workerEntry, ["--model-cache-directory", join(libraryDirectory, "models")], {
      env: { ...process.env, ...WORKER_ENVIRONMENT, [LOG_STARTED]: String(started) },
      stdio: ["inherit", "inherit", "pipe", "ipc"],
      // Advanced serialization keeps bytes as bytes across the channel.
      serialization: "advanced",
    });
    // A send racing the worker's death reports here; without a listener it would crash the library.
    child.on("error", (cause) => log("error", "the worker's channel failed", {}, cause));
    child.once("exit", (code) => {
      if (code !== 0) log("error", "worker process stopped", { code: code ?? undefined });
    });
    readOutput([child.stderr], {
      onRecord: (record) => logFile.write("worker", record),
      onLine: (line) => process.stderr.write(`${line}\n`),
    });
    worker.offer(ipcPort(child));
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

const { server, webHost } = await makeLibraryServer({
  libraryDirectory,
  appVersion,
  rendererDirectory,
  workerPorts: worker.source,
  listen: { hostname: values.host, port, publicUrl },
});

const launched: Effect.Effect<never, unknown> = Layer.launch(server);
const fiber = Effect.runFork(launched.pipe(Effect.provide(layerLog)));
let stopping = false;
// The library goes first: it hands its running jobs back while the worker can still answer.
const stop = (code: number) => {
  if (stopping) return;
  stopping = true;
  Effect.runFork(Fiber.interrupt(fiber)).addObserver(() =>
    workers.stop().then(() => process.exit(code)),
  );
};
fiber.addObserver((exit) => {
  if (stopping || Exit.isSuccess(exit)) return;
  const cause = Cause.squash(exit.cause);
  log("error", "the library stopped", {}, cause);
  console.error(`inkling could not open the library: ${errorMessage(cause)}`);
  stop(1);
});
process.once("SIGINT", () => stop(0));
process.once("SIGTERM", () => stop(0));

const access = values["new-link"] ? await webHost.reset() : await webHost.status();
if (!access.url) {
  console.error(access.error ?? "inkling could not open web access");
  stop(1);
} else {
  console.log(`inkling is serving the library in ${libraryDirectory}`);
  console.log("Open this link in a browser to sign it in. Anyone with it can open your library:");
  console.log(`  ${access.url}`);
  if (values["new-link"]) console.log("Browsers signed in with an older link are signed out.");
}
