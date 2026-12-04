import { WORKER_ENVIRONMENT } from "@inkling/contracts/jobs";
import { ipcPort } from "@inkling/rpc-electron/ipc-port";
import { latestPort } from "@inkling/rpc-electron/server";
import { supervise } from "@inkling/rpc-electron/supervise";
import { Cause, Effect, Exit, Fiber, Layer } from "effect";
import { fork } from "node:child_process";
import { existsSync } from "node:fs";
import { readFile } from "node:fs/promises";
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

const worker = latestPort();
const workerEntry = fileURLToPath(import.meta.resolve("@inkling/jobs/serve-worker"));
const workers = supervise({
  spawn: () => {
    const child = fork(workerEntry, ["--model-cache-directory", join(libraryDirectory, "models")], {
      env: { ...process.env, ...WORKER_ENVIRONMENT },
      // Advanced serialization keeps bytes as bytes across the channel.
      serialization: "advanced",
    });
    // A send racing the worker's death reports here; without a listener it would crash the library.
    child.on("error", (cause) => console.error(`the worker's channel failed: ${cause.message}`));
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
    console.error(
      `the worker keeps stopping (exit code ${code}); background jobs wait until inkling starts again`,
    ),
});

const { server, webHost } = await makeLibraryServer({
  libraryDirectory,
  appVersion,
  rendererDirectory,
  workerPorts: worker.source,
  listen: { hostname: values.host, port, publicUrl },
});

const launched: Effect.Effect<never, unknown> = Layer.launch(server);
const fiber = Effect.runFork(launched);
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
  console.error(`inkling could not open the library: ${errorMessage(Cause.squash(exit.cause))}`);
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
