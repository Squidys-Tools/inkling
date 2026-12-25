import { LibraryRpcs } from "@inkling/contracts";
import {
  type ShellThumbnailReply,
  type ShellThumbnailRequest,
  WORKER_ENVIRONMENT,
} from "@inkling/contracts/jobs";
import { superviseForkedWorker } from "@inkling/library/forked-worker";
import { makeLibraryServer } from "@inkling/library/library-server";
import { layerPlatform } from "@inkling/rpc-electron/client-main";
import {
  launchStep,
  log,
  LOG_STARTED,
  type LogRecord,
  logUncaughtErrors,
  sendLogTo,
} from "@inkling/rpc-electron/log";
import { type LogSource, openLog } from "@inkling/rpc-electron/log-file";
import { layerLog } from "@inkling/rpc-electron/logger";
import { createPeer, type Peer } from "@inkling/rpc-electron/peer";
import { connect } from "@inkling/rpc-electron/promise-client";
import { latestPort, layerProtocol, queuedPorts } from "@inkling/rpc-electron/server";
import { hangUp, socketPort, type SocketPort } from "@inkling/rpc-electron/socket-port";
import { watchStalls } from "@inkling/rpc-electron/stalls";
import { Cause, Effect, Exit, Fiber, Layer } from "effect";
import { spawn } from "node:child_process";
import { chmod, rm } from "node:fs/promises";
import { createConnection, createServer, type Server, type Socket } from "node:net";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { prepareSocketDirectory, serviceAddress, serviceToken } from "./address.ts";
import { acceptConnection, greetService } from "./handshake.ts";
import { createIdleWorker } from "./idle-worker.ts";
import { createIntake } from "./intake.ts";
import { writeServiceLaunch } from "./launch.ts";
import type { AppCalls, Handlers, ServiceCalls } from "./protocol.ts";
import { createTray } from "./tray.ts";

// inkling's background service: the only owner of the library. It holds the database, the job
// queue and the captures that arrive from outside, and runs without Electron's windows. The app
// starts it, connects to it over a local socket, and may leave it running when it quits.

const flag = (name: string) => {
  const index = process.argv.indexOf(name);
  return index < 0 ? undefined : process.argv[index + 1];
};
const required = (name: string) => {
  const value = flag(name);
  if (!value) throw new Error(`${name} is required`);
  return value;
};
const libraryDirectory = required("--library-directory");
const appVersion = required("--app-version");
const build = required("--build");
const picturesDirectory = required("--pictures-directory");
const appExecutable = required("--app-executable");
const appArguments = process.argv.flatMap((argument, index) =>
  process.argv[index - 1] === "--app-argument" ? [argument] : [],
);
// The packaged app ships the pinned models and the tray helper; a development build
// downloads the models into the library's own folder and has no tray.
const packaged = process.argv.includes("--packaged");
const trayExecutable = join(
  process.resourcesPath,
  "companion",
  process.platform === "win32" ? "inkling-companion.exe" : "inkling-companion",
);

// How long an app that just left has to come back, and a new service to hear from one.
const reconnectMillis = 10_000;
const firstAppMillis = 30_000;
// How long the service stays after the last AI tool or command, for its next one.
const agentLingerMillis = 3 * 60_000;
const stopMillis = 30_000;
// How long a connection has to close its side once the service has ended its own.
const hangUpMillis = 2_000;

// The app writes the log while it is connected; otherwise the service does.
let app: Peer<AppCalls> | undefined;
let logFile: ReturnType<typeof openLog> | undefined;
const logDirectory = join(libraryDirectory, "logs");
const writeHere = (source: LogSource, record: LogRecord) =>
  (logFile ??= openLog({ directory: logDirectory })).write(source, record);
const write = (source: LogSource, record: LogRecord) => {
  if (!app) return writeHere(source, record);
  void app.call("log", { source, record }).catch(() => writeHere(source, record));
};
const started = Number(process.env[LOG_STARTED]) || Math.round(performance.timeOrigin);
sendLogTo((record) => write("library", record), started);
logUncaughtErrors();
watchStalls();
launchStep("library process started", { pid: process.pid });
// The bundle has loaded by the time its first line runs.
launchStep("library code loaded");

// Programs started from here are apps and helpers of their own, not more copies of this one.
const { ELECTRON_RUN_AS_NODE: _runAsNode, [LOG_STARTED]: _logStarted, ...outsideEnv } = process.env;

const address = serviceAddress(libraryDirectory);
const token = await serviceToken(libraryDirectory);
const identity = { build, pid: process.pid };

const sockets = new Set<Socket>();
const clients = queuedPorts();
// AI tools and the `inkling` command, which get a narrow library of their own.
const agents = queuedPorts();
const agentSockets = new Set<Socket>();
// A connection made while the library is being set up waits its turn.
const early: Socket[] = [];
let accept: (socket: Socket) => void = (socket) => early.push(socket);
const server: Server = createServer((socket) => {
  sockets.add(socket);
  socket.once("close", () => sockets.delete(socket));
  accept(socket);
});

const listen = () =>
  new Promise<NodeJS.ErrnoException | null>((resolve) => {
    server.once("error", resolve);
    server.listen(address, () => {
      server.off("error", resolve);
      resolve(null);
    });
  });
const answers = () =>
  new Promise<boolean>((resolve) => {
    const socket = createConnection(address);
    socket.once("connect", () => {
      socket.destroy();
      resolve(true);
    });
    socket.once("error", () => resolve(false));
  });

await prepareSocketDirectory(address, libraryDirectory);
let failure = await listen();
if (failure?.code === "EADDRINUSE") {
  // Another service has this library, or a socket was left behind by one that crashed.
  if (await answers()) process.exit(0);
  if (process.platform !== "win32") await rm(address, { force: true });
  failure = await listen();
}
if (failure) {
  log("error", "the library service cannot listen", {}, failure);
  process.exit(1);
}
if (process.platform !== "win32") await chmod(address, 0o600);
await writeServiceLaunch(libraryDirectory, {
  appExecutable,
  appArguments,
  picturesDirectory,
  packaged,
}).catch((error) => log("warn", "how to start the service was not noted", {}, error));

const worker = latestPort();
const idleWorker = createIdleWorker({
  away: () => !app && !stopping,
  waitForIdleJobs: async () => (await library()).waitForIdleJobs({}),
  recycle: () => {
    log("info", "restarting the idle worker to free its memory");
    workers.recycle();
  },
});
const bundleDirectory = dirname(fileURLToPath(import.meta.url));
const bundledModels = packaged ? join(process.resourcesPath, "models") : undefined;
const workers = superviseForkedWorker({
  entry: join(bundleDirectory, "worker.mjs"),
  args: [
    "--model-cache-directory",
    join(libraryDirectory, "models"),
    ...(bundledModels ? ["--bundled-model-directory", bundledModels] : []),
    // Linux has no system thumbnailer to borrow from the app.
    ...(process.platform === "linux" ? [] : ["--shell-thumbnails"]),
  ],
  env: { ...process.env, ...WORKER_ENVIRONMENT, [LOG_STARTED]: String(started) },
  offer: (port) => worker.offer(idleWorker.watch(port)),
  onRecord: (record) => write("worker", record),
});
workers.onMessage((message, reply) => {
  const request = message as ShellThumbnailRequest;
  if (request.type !== "shell-thumbnail") return;
  const answer = (png: Uint8Array | null) =>
    reply({ type: "shell-thumbnail", id: request.id, png } satisfies ShellThumbnailReply);
  if (!app) return answer(null);
  void app.call("shellThumbnail", { path: request.path, edge: request.edge }).then(
    (png) => answer(png === null ? null : Buffer.from(png, "base64")),
    () => answer(null),
  );
});

const { server: libraryServer } = await makeLibraryServer({
  libraryDirectory,
  appVersion,
  rendererDirectory: join(bundleDirectory, "..", "renderer"),
  workerPorts: worker.source,
  desktopProtocol: layerProtocol(clients.source),
  agentProtocol: layerProtocol(agents.source),
});
const launched: Effect.Effect<never, unknown> = Layer.launch(libraryServer);
const fiber = Effect.runFork(launched.pipe(Effect.provide(layerLog)));

// The service's own client to its library, for the captures it saves itself.
const openOwnClient = async () => {
  const port = socketPort(createConnection(address));
  await greetService(port, token, "library");
  return connect(LibraryRpcs, layerPlatform(port));
};
let ownClient: ReturnType<typeof openOwnClient> | undefined;
const library = async () => (await (ownClient ??= openOwnClient())).client;

let keepRunning = false;
let stopping = false;
let cannotOpen: string | undefined;
let exitTimer: NodeJS.Timeout | undefined;
const appWaiters: ((connected: Peer<AppCalls>) => void)[] = [];

/** Keeps a planned exit from happening, also one that is waiting for jobs to finish. */
let exitPlan = 0;
function stay() {
  clearTimeout(exitTimer);
  exitPlan++;
}

/**
 * With no app connected, the service stays only for a user who asked it to, or while an AI
 * tool or command is connected. After one of those, it first finishes what that one saved.
 */
function exitWithoutAnApp(after: number, { afterJobs = false } = {}) {
  stay();
  const plan = exitPlan;
  const unused = () =>
    plan === exitPlan && !app && !agentSockets.size && (!keepRunning || Boolean(cannotOpen));
  exitTimer = setTimeout(async () => {
    if (!unused()) return;
    if (afterJobs && !cannotOpen)
      await library()
        .then((client) => client.waitForIdleJobs({}))
        .catch((error) => log("warn", "could not wait for jobs before stopping", {}, error));
    if (unused()) void stop();
  }, after);
}

function admitAgent(socket: Socket, port: SocketPort) {
  // With no library open, nothing would ever answer: closing tells the caller so.
  if (cannotOpen) return void socket.destroy();
  stay();
  agentSockets.add(socket);
  socket.once("close", () => {
    agentSockets.delete(socket);
    if (!app && !agentSockets.size && !stopping)
      exitWithoutAnApp(agentLingerMillis, { afterJobs: true });
  });
  agents.offer(port);
}

const openApp = async () => {
  if (app) return app;
  const connected = new Promise<Peer<AppCalls>>((resolve, reject) => {
    appWaiters.push(resolve);
    setTimeout(() => reject(new Error("inkling did not open")), firstAppMillis).unref();
  });
  const child = spawn(appExecutable, appArguments, {
    detached: true,
    stdio: "ignore",
    env: outsideEnv,
  });
  child.on("error", (cause) => log("error", "inkling could not be opened", {}, cause));
  child.unref();
  return connected;
};

const intake = createIntake({
  libraryDirectory,
  picturesDirectory,
  library,
  app: () => app,
  openApp,
});
const tray = createTray({
  executable: packaged ? trayExecutable : undefined,
  args: ["--tray", "--library-directory", libraryDirectory, "--inkling-executable", appExecutable],
  env: outsideEnv,
  onQuit: () => {
    log("info", "quit from the tray");
    if (!app) return void stop();
    // The app stops the service once it has finished; the timer covers one that cannot.
    void app.call("quit").catch(() => stop());
    setTimeout(() => void stop(), stopMillis).unref();
  },
});

const serviceCalls: Handlers<ServiceCalls> = {
  ...intake.calls,
  setKeepRunning: (enabled) => {
    keepRunning = enabled;
    tray.set(enabled);
  },
  // Answered before it starts, and the app waits for its connection to close.
  stop: () => void setImmediate(() => void stop()),
};

function adopt(port: SocketPort) {
  const connected = createPeer<AppCalls>(port, serviceCalls);
  app?.close();
  app = connected;
  stay();
  // The app writes the log from here on.
  logFile?.close();
  logFile = undefined;
  for (const resolve of appWaiters.splice(0)) resolve(connected);
  intake.appConnected();
  if (cannotOpen) void connected.call("cannotOpen", cannotOpen).catch(() => {});
  void connected.closed.then(() => {
    if (app !== connected) return;
    app = undefined;
    if (!stopping) exitWithoutAnApp(reconnectMillis);
  });
}

accept = (socket) => {
  if (stopping) return void socket.destroy();
  const port = socketPort(socket);
  void acceptConnection(port, token, identity)
    .then((role) => {
      if (role === "library") clients.offer(port);
      else if (role === "host") adopt(port);
      else if (role === "agent") admitAgent(socket, port);
      else socket.destroy();
    })
    .catch(() => socket.destroy());
};
for (const socket of early.splice(0)) accept(socket);
exitWithoutAnApp(firstAppMillis);

async function stop(code = 0) {
  if (stopping) return;
  stopping = true;
  stay();
  // A step that hangs must not leave a process nobody can see holding the library.
  setTimeout(() => process.exit(1), stopMillis).unref();
  tray.set(false);
  await intake.stop();
  await (await ownClient?.catch(() => undefined))?.close();
  // The library goes first: it hands its running jobs back while the worker can still answer.
  await Effect.runPromise(Fiber.interrupt(fiber));
  await workers.stop();
  log("info", "library process closed");
  // Closing every connection is how the app learns the library is closed.
  server.close();
  await hangUp(sockets, hangUpMillis);
  process.exit(code);
}

// A library that fails to open, such as one from a newer schema, leaves this process
// idle rather than crashing, so the app shows why instead of starting it again.
fiber.addObserver((exit) => {
  if (stopping || Exit.isSuccess(exit)) return;
  log("error", "the library stopped", {}, Cause.squash(exit.cause));
  const reason = Cause.squash(exit.cause);
  cannotOpen = reason instanceof Error ? reason.message : String(reason);
  for (const socket of agentSockets) socket.destroy();
  void app?.call("cannotOpen", cannotOpen).catch(() => {});
});

void intake.start().catch((error) => log("error", "capture startup did not finish", {}, error));

setInterval(
  () => log("info", "memory", { libraryMB: Math.round(process.memoryUsage.rss() / 1024 ** 2) }),
  15 * 60_000,
).unref();
setInterval(
  () =>
    void idleWorker
      .check()
      .catch((error) => log("warn", "the idle worker could not be checked", {}, error)),
  15_000,
).unref();
process.on("SIGTERM", () => void stop());
process.on("SIGINT", () => void stop());
// Closing the terminal the app was started from must not take the library with it.
process.on("SIGHUP", () => {});
