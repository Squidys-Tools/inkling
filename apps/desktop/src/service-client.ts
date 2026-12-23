import { log } from "@inkling/rpc-electron/log";
import { createPeer, type Peer } from "@inkling/rpc-electron/peer";
import type { Port } from "@inkling/rpc-electron/server";
import { socketPort } from "@inkling/rpc-electron/socket-port";
import { MessageChannelMain, type WebContents } from "electron";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { createConnection } from "node:net";
import { join } from "node:path";
import { channels } from "./channels.ts";
import { prepareSocketDirectory, serviceAddress, serviceToken } from "./service/address.ts";
import { greetService, type Role } from "./service/handshake.ts";
import type { AppCalls, Handlers, ServiceCalls } from "./service/protocol.ts";
import { reachService } from "./service/reach.ts";

/** Tells a service left by another build of inkling apart, so it is replaced. */
export function serviceBuild(version: string, bundleDirectory: string) {
  const hash = createHash("sha256");
  for (const file of ["service.mjs", "worker.mjs"])
    hash.update(readFileSync(join(bundleDirectory, file)));
  return `${version}:${hash.digest("hex").slice(0, 16)}`;
}

/** The program that runs the service: inkling's own, acting as Node. */
export function serviceProgram({
  execPath,
  appImage,
  bundleDirectory,
}: {
  execPath: string;
  appImage: string | undefined;
  bundleDirectory: string;
}) {
  if (!appImage) return { executable: execPath, args: [join(bundleDirectory, "service.mjs")] };
  // An AppImage's files go when it exits, so the service is a run of its own, which finds its
  // script in its own mount. `--no-sandbox` keeps the launcher from adding it before `-e`.
  const script =
    "import(require('node:url').pathToFileURL(require('node:path')" +
    ".join(process.resourcesPath,'app.asar/dist/desktop/service.mjs')))";
  return { executable: appImage, args: ["-e", script, "--", "--no-sandbox"] };
}

const restartsPerMinute = 3;

/**
 * The app's end of the library service: starts it when none runs, keeps the app's own
 * connection to it, and hands each window its own line to the library.
 */
export function createServiceClient({
  libraryDirectory,
  build,
  program,
  environment,
  handlers,
  onConnected,
  onCannotOpen,
}: {
  libraryDirectory: string;
  build: string;
  program: () => { executable: string; args: string[] };
  environment: () => NodeJS.ProcessEnv;
  handlers: Handlers<AppCalls>;
  /** Each time a service is reached, to tell it what this app wants of it. */
  onConnected: (service: Peer<ServiceCalls>) => void;
  onCannotOpen: (reason: string) => void;
}) {
  const address = serviceAddress(libraryDirectory);
  const windows = new Set<WebContents>();
  let mainClient: ((port: Port) => void) | undefined;
  let current: Promise<{ peer: Peer<ServiceCalls>; pid: number }> | undefined;
  let connected: { peer: Peer<ServiceCalls>; pid: number } | undefined;
  let closing = false;
  let drops: number[] = [];

  const dial = async (role: Role) => {
    const socket = createConnection(address);
    try {
      await once(socket, "connect");
      const port = socketPort(socket);
      const identity = await greetService(port, await serviceToken(libraryDirectory), role);
      return { port, identity };
    } catch (error) {
      socket.destroy();
      throw error;
    }
  };

  const start = () => {
    const { executable, args } = program();
    const child = spawn(executable, args, {
      detached: true,
      stdio: "ignore",
      windowsHide: true,
      cwd: libraryDirectory,
      env: { ...environment(), ELECTRON_RUN_AS_NODE: "1" },
    });
    child.on("error", (cause) => log("error", "the library service could not start", {}, cause));
    child.unref();
    return child;
  };

  const reach = async () => {
    await serviceToken(libraryDirectory);
    await prepareSocketDirectory(address, libraryDirectory);
    const { peer, pid } = await reachService({
      build,
      dial: async () => {
        const { port, identity } = await dial("host");
        const peer = createPeer<ServiceCalls>(port, handlers);
        const stop = async () => {
          await peer.call("stop");
          await peer.closed;
        };
        return { peer, pid: identity.pid, build: identity.build, stop };
      },
      start: () => {
        const child = start();
        return { running: () => child.exitCode === null && child.signalCode === null };
      },
    });
    return { peer, pid };
  };

  const giveUp = () =>
    onCannotOpen(
      "The library process keeps stopping. Your library is unchanged; quit and open inkling again.",
    );

  /** Carries a window's messages between its port and a connection of its own. */
  const relay = async (contents: WebContents) => {
    const { port1, port2 } = new MessageChannelMain();
    // The page's first messages wait on the port until the connection is there.
    contents.postMessage(channels.libraryPort, null, [port2]);
    try {
      const { port } = await dial("library");
      port.on("message", ({ data }) => port1.postMessage(data));
      port.on("close", () => port1.close());
      port1.on("message", ({ data }) => port.postMessage(data));
      port1.on("close", () => port.close());
      port.start();
      port1.start();
    } catch (error) {
      port1.close();
      if (!closing) log("error", "a window could not reach the library", {}, error);
    }
  };

  const connectMain = async () => {
    if (!mainClient) return;
    try {
      mainClient((await dial("library")).port);
    } catch (error) {
      if (!closing) log("error", "the app could not reach the library", {}, error);
    }
  };

  const connect = () => {
    const next = reach();
    current = next;
    void next.then(
      async (service) => {
        if (closing) return;
        connected = service;
        onConnected(service.peer);
        for (const contents of windows) if (!contents.isDestroyed()) void relay(contents);
        void connectMain();
        await service.peer.closed;
        if (closing || current !== next) return;
        connected = undefined;
        log("error", "the library service stopped");
        const now = Date.now();
        drops = [...drops.filter((at) => now - at < 60_000), now];
        if (drops.length > restartsPerMinute) giveUp();
        else connect();
      },
      (error) => {
        log("error", "the library service could not be reached", {}, error);
        if (!closing) giveUp();
      },
    );
  };

  return {
    start() {
      if (!current) connect();
    },
    /** Whether this app has stopped or left the service. */
    closing: () => closing,
    /** Starts a service again after `stop`, as when an update did not install. */
    resume() {
      closing = false;
      connected = undefined;
      connect();
    },
    /** The service's calls, once it is reached. */
    async service() {
      if (!current) connect();
      return (await current!).peer;
    },
    /** Sends `contents` a port now (a reloaded page asks again), and a new one after every restart. */
    attach(contents: WebContents) {
      if (!windows.has(contents)) {
        windows.add(contents);
        contents.once("destroyed", () => windows.delete(contents));
      }
      if (connected) void relay(contents);
    },
    /** Gives main's own client a port now and a new one after every restart. */
    attachMain(onPort: (port: Port) => void) {
      mainClient = onPort;
      if (connected) void connectMain();
    },
    /** Has the service hand running jobs back and close the database, then waits for it. */
    async stop() {
      closing = true;
      const service = await current?.catch(() => undefined);
      if (!service) return;
      // It can already be gone, which is what was asked.
      await service.peer.call("stop").catch(() => {});
      await service.peer.closed;
    },
    /** Leaves the service running without this app. */
    async detach() {
      closing = true;
      (await current?.catch(() => undefined))?.peer.close();
    },
    /** Force-kills the service when a bounded cleanup failure must not leave it invisible. */
    kill() {
      closing = true;
      if (!connected) return;
      try {
        process.kill(connected.pid, "SIGKILL");
      } catch {
        // It exited first.
      }
    },
  };
}
