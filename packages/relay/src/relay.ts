import { createHash, randomBytes } from "node:crypto";
import { createServer as createHttpServer, type IncomingMessage } from "node:http";
import { createServer as createNetServer, type Socket } from "node:net";
import type { Duplex } from "node:stream";
import { createWebSocketStream, WebSocket, WebSocketServer } from "ws";
import { readClientHello } from "./sni.ts";
import { splice } from "./splice.ts";

/** The libraries a relay serves: each hostname and the SHA-256 of its library's token. */
export type RelayConfig = { libraries: Record<string, string> };

export const hashToken = (token: string) => createHash("sha256").update(token).digest("hex");

const helloTimeoutMillis = 10_000;
const streamTimeoutMillis = 10_000;
const maxPendingPerLibrary = 64;
const heartbeatMillis = 30_000;
const maxFrameBytes = 1024 * 1024;
const maxHandshaking = 1024;

type Tunnel = WebSocket & { alive?: boolean; tokenHash?: string };

type Pending = {
  hostname: string;
  socket: Socket;
  hello: Buffer;
  timer: ReturnType<typeof setTimeout>;
};

/**
 * Passes each browser connection to the library its TLS ClientHello names, over a
 * WebSocket that library opens for it. TLS ends in the library, so the relay never
 * sees a request, a cookie or the library's content. See docs/tech-stack.md.
 */
export function createRelay({ loadConfig }: { loadConfig: () => Promise<RelayConfig> }) {
  const tunnels = new Map<string, Tunnel>();
  const pending = new Map<string, Pending>();
  const upgrades = new WebSocketServer({ noServer: true, maxPayload: maxFrameBytes });

  const libraryFor = async (request: IncomingMessage) => {
    const header = request.headers.authorization;
    if (!header?.startsWith("Bearer ")) return undefined;
    const tokenHash = hashToken(header.slice("Bearer ".length));
    const { libraries } = await loadConfig();
    const hostname = Object.entries(libraries).find(([, expected]) => expected === tokenHash)?.[0];
    return hostname === undefined ? undefined : { hostname, tokenHash };
  };

  // An upgrade's socket is ours alone, so nothing else closes it after the answer.
  const refuse = (socket: Duplex, status: string) => {
    if (socket.destroyed) return;
    socket.once("finish", () => socket.destroy());
    socket.end(`HTTP/1.1 ${status}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n`);
  };

  const control = createHttpServer((_, response) => response.writeHead(404).end());
  control.on("upgrade", (request: IncomingMessage, socket: Duplex, head: Buffer) => {
    socket.on("error", () => socket.destroy());
    const upgrade = async () => {
      const library = await libraryFor(request);
      if (socket.destroyed) return;
      if (!library) return refuse(socket, "401 Unauthorized");
      const path = URL.parse(request.url ?? "/", "http://relay")?.pathname;
      if (path === "/tunnel")
        return upgrades.handleUpgrade(request, socket, head, (ws) => openTunnel(library, ws));
      const id = path && /^\/stream\/([\w-]{22})$/.exec(path)?.[1];
      const waiting = id ? pending.get(id) : undefined;
      // A stream belongs to the library its connection asked for, whatever token dials it.
      if (!id || !waiting || waiting.hostname !== library.hostname)
        return refuse(socket, "404 Not Found");
      // Claimed only once upgraded: an upgrade that aborts leaves the timeout to clean up.
      upgrades.handleUpgrade(request, socket, head, (ws) => {
        if (pending.get(id) !== waiting || waiting.socket.destroyed) return ws.terminate();
        pending.delete(id);
        clearTimeout(waiting.timer);
        join(waiting, ws);
      });
    };
    upgrade().catch(() => refuse(socket, "500 Internal Server Error"));
  });

  function openTunnel(
    { hostname, tokenHash }: { hostname: string; tokenHash: string },
    ws: Tunnel,
  ) {
    // The newest tunnel wins: a library that restarts replaces the one it left behind.
    tunnels.get(hostname)?.close(4000, "replaced");
    tunnels.set(hostname, ws);
    ws.tokenHash = tokenHash;
    ws.alive = true;
    ws.on("pong", () => {
      ws.alive = true;
    });
    ws.on("message", () => ws.terminate());
    ws.on("error", () => ws.terminate());
    ws.once("close", () => {
      if (tunnels.get(hostname) === ws) tunnels.delete(hostname);
    });
  }

  function join({ socket, hello }: Pending, ws: WebSocket) {
    const remote = createWebSocketStream(ws);
    splice(socket, remote);
    remote.write(hello);
    socket.resume();
  }

  const heartbeat = setInterval(() => {
    for (const ws of tunnels.values()) {
      if (!ws.alive) {
        ws.terminate();
        continue;
      }
      ws.alive = false;
      ws.ping();
    }
  }, heartbeatMillis);

  const connections = new Set<Socket>();
  let handshaking = 0;
  const publicServer = createNetServer((socket) => {
    connections.add(socket);
    socket.once("close", () => connections.delete(socket));
    socket.on("error", () => socket.destroy());
    if (handshaking >= maxHandshaking) return socket.destroy();
    handshaking++;
    const timer = setTimeout(() => socket.destroy(), helloTimeoutMillis);
    const done = () => {
      clearTimeout(timer);
      socket.off("data", onData);
      socket.off("close", done);
      handshaking--;
    };
    socket.once("close", done);
    const chunks: Buffer[] = [];
    let length = 0;
    let needed = 5;
    const onData = (chunk: Buffer) => {
      chunks.push(chunk);
      length += chunk.length;
      if (length < needed) return;
      const bytes = Buffer.concat(chunks);
      chunks.splice(0, chunks.length, bytes);
      const hello = readClientHello(bytes);
      // Past the record header, the hello is incomplete only until its whole record arrives.
      if (hello.status === "incomplete") {
        needed = 5 + ((bytes[3] << 8) | bytes[4]);
        return;
      }
      done();
      socket.pause();
      if (hello.status !== "complete" || !hello.hostname) return socket.destroy();
      void route(hello.hostname, socket, bytes);
    };
    socket.on("data", onData);
  });

  async function route(hostname: string, socket: Socket, hello: Buffer) {
    if (!tunnels.has(hostname)) return socket.destroy();
    const config = await loadConfig().catch(() => undefined);
    if (!config) return socket.destroy();
    const tunnel = tunnels.get(hostname);
    if (socket.destroyed || tunnel?.readyState !== WebSocket.OPEN) return socket.destroy();
    // A library removed from the config, or given a new token, loses its tunnel here.
    if (
      !Object.hasOwn(config.libraries, hostname) ||
      config.libraries[hostname] !== tunnel.tokenHash
    ) {
      tunnel.close(4001, "removed");
      return socket.destroy();
    }
    let waiting = 0;
    for (const entry of pending.values()) if (entry.hostname === hostname) waiting++;
    if (waiting >= maxPendingPerLibrary) return socket.destroy();
    const id = randomBytes(16).toString("base64url");
    const timer = setTimeout(() => {
      pending.delete(id);
      socket.destroy();
    }, streamTimeoutMillis);
    pending.set(id, { hostname, socket, hello, timer });
    socket.once("close", () => {
      if (pending.get(id)?.socket !== socket) return;
      clearTimeout(timer);
      pending.delete(id);
    });
    tunnel.send(JSON.stringify({ type: "open", id }));
  }

  return {
    control,
    publicServer,
    close: async () => {
      clearInterval(heartbeat);
      for (const ws of tunnels.values()) ws.terminate();
      for (const { socket, timer } of pending.values()) {
        clearTimeout(timer);
        socket.destroy();
      }
      pending.clear();
      for (const socket of connections) socket.destroy();
      for (const ws of upgrades.clients) ws.terminate();
      upgrades.close();
      control.closeAllConnections();
      await Promise.all(
        [control, publicServer].map(
          (server) => new Promise<void>((resolve) => server.close(() => resolve())),
        ),
      );
    },
  };
}
