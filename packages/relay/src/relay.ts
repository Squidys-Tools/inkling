import { createHash, randomBytes } from "node:crypto";
import { createServer as createHttpServer, type IncomingMessage } from "node:http";
import { createServer as createNetServer, type Socket } from "node:net";
import type { Duplex } from "node:stream";
import { createWebSocketStream, WebSocketServer, type WebSocket } from "ws";
import { maxClientHelloBytes, readClientHello } from "./sni.ts";

/** The libraries a relay serves: each hostname and the SHA-256 of its library's token. */
export type RelayConfig = { libraries: Record<string, string> };

export const hashToken = (token: string) => createHash("sha256").update(token).digest("hex");

const helloTimeoutMillis = 10_000;
const streamTimeoutMillis = 10_000;
const maxPendingPerLibrary = 64;
const heartbeatMillis = 30_000;
const maxFrameBytes = 1024 * 1024;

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
  const tunnels = new Map<string, WebSocket & { alive?: boolean }>();
  const pending = new Map<string, Pending>();
  const upgrades = new WebSocketServer({ noServer: true, maxPayload: maxFrameBytes });

  const hostnameFor = async (request: IncomingMessage) => {
    const header = request.headers.authorization;
    if (!header?.startsWith("Bearer ")) return undefined;
    const hash = hashToken(header.slice("Bearer ".length));
    const { libraries } = await loadConfig();
    return Object.entries(libraries).find(([, expected]) => expected === hash)?.[0];
  };

  const refuse = (socket: Duplex, status: string) =>
    socket.end(`HTTP/1.1 ${status}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n`);

  const control = createHttpServer((_, response) => response.writeHead(404).end());
  control.on("upgrade", (request: IncomingMessage, socket: Duplex, head: Buffer) => {
    socket.on("error", () => socket.destroy());
    void hostnameFor(request).then(
      (hostname) => {
        const path = new URL(request.url ?? "/", "http://relay").pathname;
        if (!hostname) return refuse(socket, "401 Unauthorized");
        if (path === "/tunnel")
          return upgrades.handleUpgrade(request, socket, head, (ws) => openTunnel(hostname, ws));
        const id = /^\/stream\/([\w-]{22})$/.exec(path)?.[1];
        const waiting = id ? pending.get(id) : undefined;
        // A stream belongs to the library its connection asked for, whatever token dials it.
        if (!id || !waiting || waiting.hostname !== hostname)
          return refuse(socket, "404 Not Found");
        pending.delete(id);
        clearTimeout(waiting.timer);
        upgrades.handleUpgrade(request, socket, head, (ws) => join(waiting, ws));
      },
      () => refuse(socket, "500 Internal Server Error"),
    );
  });

  function openTunnel(hostname: string, ws: WebSocket & { alive?: boolean }) {
    // The newest tunnel wins: a library that restarts replaces the one it left behind.
    tunnels.get(hostname)?.close(4000, "replaced");
    tunnels.set(hostname, ws);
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
    const close = () => {
      socket.destroy();
      remote.destroy();
    };
    socket.on("error", close).on("close", close);
    remote.on("error", close).on("close", close);
    remote.write(hello);
    socket.pipe(remote);
    remote.pipe(socket);
    socket.resume();
  }

  const heartbeat = setInterval(() => {
    for (const ws of tunnels.values()) {
      if (!ws.alive) ws.terminate();
      ws.alive = false;
      ws.ping();
    }
  }, heartbeatMillis);

  const connections = new Set<Socket>();
  const publicServer = createNetServer((socket) => {
    connections.add(socket);
    socket.once("close", () => connections.delete(socket));
    const chunks: Buffer[] = [];
    let length = 0;
    const timer = setTimeout(() => socket.destroy(), helloTimeoutMillis);
    socket.on("error", () => socket.destroy());
    socket.once("close", () => clearTimeout(timer));
    const onData = (chunk: Buffer) => {
      chunks.push(chunk);
      length += chunk.length;
      const hello = readClientHello(Buffer.concat(chunks));
      if (hello.status === "incomplete" && length < maxClientHelloBytes) return;
      socket.off("data", onData);
      socket.pause();
      clearTimeout(timer);
      if (hello.status !== "complete" || !hello.hostname) return socket.destroy();
      void route(hello.hostname, socket, Buffer.concat(chunks));
    };
    socket.on("data", onData);
  });

  async function route(hostname: string, socket: Socket, hello: Buffer) {
    const tunnel = tunnels.get(hostname);
    const { libraries } = await loadConfig().catch(() => ({ libraries: {} }));
    // A library removed from the config loses its tunnel at its next connection.
    if (!tunnel || !(hostname in libraries)) {
      tunnel?.close(4001, "removed");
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
