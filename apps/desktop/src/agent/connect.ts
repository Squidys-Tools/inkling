import { AgentRpcs } from "@inkling/contracts/agent";
import { WORKER_ENVIRONMENT } from "@inkling/contracts/jobs";
import { layerPlatform } from "@inkling/rpc-electron/client-main";
import { connect, type PromiseClient } from "@inkling/rpc-electron/promise-client";
import { socketPort } from "@inkling/rpc-electron/socket-port";
import type { RpcGroup } from "effect/rpc";
import { once } from "node:events";
import { existsSync } from "node:fs";
import { createConnection } from "node:net";
import { join } from "node:path";
import { rustServiceChosen } from "../rust-service.ts";
import { prepareSocketDirectory, serviceAddress, serviceToken } from "../service/address.ts";
import { greetService } from "../service/handshake.ts";
import {
  readServiceLaunch,
  serviceArguments,
  serviceBuild,
  serviceProgram,
  startService,
} from "../service/launch.ts";
import { reachService } from "../service/reach.ts";

// The command line's and the MCP server's end of the library service. It connects when there is
// something to ask and leaves again, so a tool left open never keeps the service running.

type AgentCalls = PromiseClient<RpcGroup.Rpcs<typeof AgentRpcs>>;
export type AgentCall = keyof AgentCalls;
type Payload<Name extends AgentCall> = Parameters<AgentCalls[Name]>[0];
type Answer<Name extends AgentCall> = Awaited<ReturnType<AgentCalls[Name]>>;

/** Something the user can act on, worded for them. */
export class AgentUnavailable extends Error {}

class ConnectionLost extends AgentUnavailable {
  constructor() {
    super("The connection to inkling closed. Try again, or open inkling to check the library.");
  }
}

export type ConnectOptions = {
  libraryDirectory: string;
  bundleDirectory: string;
  version: string;
  idleMillis?: number;
  callMillis?: number;
};

async function openLink({ libraryDirectory, bundleDirectory, version }: ConnectOptions) {
  // Checked first: making the token would also make a library folder at a mistyped path.
  if (!existsSync(join(libraryDirectory, "library.sqlite3")))
    throw new AgentUnavailable(
      `There is no inkling library in ${libraryDirectory}. Open inkling once, or pass --library-directory.`,
    );
  // It does not take AI tools' calls yet, and starting the other service beside it would not help.
  if (rustServiceChosen(libraryDirectory))
    throw new AgentUnavailable(
      "AI tools do not work with the Rust background service yet. Turn it off in inkling’s Settings, under General.",
    );
  const address = serviceAddress(libraryDirectory);
  const token = await serviceToken(libraryDirectory);
  await prepareSocketDirectory(address, libraryDirectory);
  const launch = await readServiceLaunch(libraryDirectory);
  const dial = async () => {
    const socket = createConnection(address);
    try {
      await once(socket, "connect");
      // A reset after this is a closed connection, not a crash of the command.
      socket.on("error", () => {});
      const closed = new Promise<void>((resolve) => socket.once("close", () => resolve()));
      const port = socketPort(socket);
      const identity = await greetService(port, token, "agent");
      return { port, socket, closed, build: identity.build, stop: async () => {} };
    } catch (error) {
      socket.destroy();
      throw error;
    }
  };
  const service = await reachService({
    // Whatever runs is used: only the app replaces a service of another version.
    build: null,
    dial,
    start: () => {
      if (!launch)
        throw new AgentUnavailable(
          "inkling is closed and this command does not know how to start it. Open inkling once, then try again.",
        );
      const program = serviceProgram({
        execPath: process.execPath,
        appImage: process.env.APPIMAGE,
        bundleDirectory,
      });
      const child = startService({
        executable: program.executable,
        args: [
          ...program.args,
          ...serviceArguments({
            libraryDirectory,
            version,
            // An AI app passes few environment variables on, too few to open a window with on
            // Linux, and the service opens inkling with its own. A build the app does not
            // share makes it start its own service in place of this one when it opens.
            build: `${serviceBuild(
              version,
              ["service.mjs", "worker.mjs"].map((file) => join(bundleDirectory, file)),
            )}:agent`,
            launch,
          }),
        ],
        libraryDirectory,
        environment: { ...process.env, ...WORKER_ENVIRONMENT },
      });
      return { running: () => child.exitCode === null && child.signalCode === null };
    },
  }).catch((error: unknown) => {
    if (error instanceof AgentUnavailable) throw error;
    throw new AgentUnavailable("inkling’s library could not be reached. Open inkling to see why.", {
      cause: error,
    });
  });
  const connection = await connect(AgentRpcs, layerPlatform(service.port));
  return {
    client: connection.client,
    closed: service.closed,
    async close() {
      await connection.close().catch(() => {});
      service.socket.destroySoon();
    },
  };
}

/** A lazy, self-closing session with one library. */
export function createAgentSession(options: ConnectOptions) {
  const { idleMillis = 60_000, callMillis = 120_000 } = options;
  let link: Promise<Awaited<ReturnType<typeof openLink>>> | undefined;
  let idle: NodeJS.Timeout | undefined;
  let running = 0;

  const drop = async () => {
    const dropped = link;
    link = undefined;
    await (await dropped?.catch(() => undefined))?.close();
  };

  const attempt = async <Name extends AgentCall>(
    name: Name,
    payload: Payload<Name>,
  ): Promise<Answer<Name>> => {
    const opening = (link ??= openLink(options));
    const current = await opening.catch((error: unknown) => {
      if (link === opening) link = undefined;
      throw error;
    });
    // A request on a connection that has gone would otherwise wait for ever.
    const lost = current.closed.then(() => {
      if (link === opening) link = undefined;
      throw new ConnectionLost();
    });
    let timer: NodeJS.Timeout | undefined;
    const late = new Promise<never>((_, reject) => {
      timer = setTimeout(
        () => reject(new AgentUnavailable("inkling did not answer in time.")),
        callMillis,
      );
    });
    try {
      const call = current.client[name] as (input: Payload<Name>) => Promise<Answer<Name>>;
      return await Promise.race([call(payload), lost, late]);
    } finally {
      clearTimeout(timer);
    }
  };

  return {
    async call<Name extends AgentCall>(name: Name, payload: Payload<Name>): Promise<Answer<Name>> {
      clearTimeout(idle);
      running++;
      try {
        return await attempt(name, payload).catch((error: unknown) => {
          // The service may have stopped just as this arrived. A save may have been made
          // before the line dropped, so only a read is asked again.
          if (error instanceof ConnectionLost && !name.startsWith("agentSave"))
            return attempt(name, payload);
          throw error;
        });
      } finally {
        if (--running === 0) {
          idle = setTimeout(() => void drop(), idleMillis);
          idle.unref();
        }
      }
    },
    async close() {
      clearTimeout(idle);
      await drop();
    },
  };
}

export type AgentSession = ReturnType<typeof createAgentSession>;
