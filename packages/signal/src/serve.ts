import type { IceServer } from "@inkling/contracts/signal";
import type { ServerWebSocket } from "bun";
import { admit, iceServersFor } from "./admit.ts";
import { clerkVerifier, originsOf, type SignalConfig } from "./auth.ts";
import { hasRoomForBrowser, join, leave, type Member, receive, type Room } from "./room.ts";

type Data = { room: string; member: Member; iceServers: IceServer[] | null };
type Socket = ServerWebSocket<Data>;

/**
 * The signaling service on Bun, with the same rules as the Worker: for development
 * and for people who host their own instead of using ours.
 */
export function serveSignal({
  port = 0,
  hostname,
  config = {},
}: {
  port?: number;
  hostname?: string;
  config?: SignalConfig;
}) {
  const verify = config.CLERK_PUBLISHABLE_KEY
    ? clerkVerifier(config.CLERK_PUBLISHABLE_KEY, originsOf(config))
    : null;
  const rooms = new Map<string, Set<Socket>>();
  const roomFor = (id: string): Room<Socket> => ({
    members: () =>
      [...(rooms.get(id) ?? [])]
        .filter((socket) => socket.readyState === 1)
        .map((socket) => [socket, socket.data.member] as const),
    send: (socket, message) => void socket.send(JSON.stringify(message)),
    close: (socket, code, reason) => socket.close(code, reason),
  });

  return Bun.serve<Data>({
    port,
    hostname,
    async fetch(request, server) {
      const admission = await admit(request, config, verify);
      if (admission instanceof Response) return admission;
      const iceServers = admission.member.role === "browser" ? await iceServersFor(config) : null;
      if (admission.member.role === "browser" && !hasRoomForBrowser(roomFor(admission.room)))
        return new Response("Too many devices", { status: 429 });
      const upgraded = server.upgrade(request, {
        data: { room: admission.room, member: admission.member, iceServers },
        headers: admission.protocol ? { "sec-websocket-protocol": admission.protocol } : {},
      });
      return upgraded ? undefined : new Response("Upgrade failed", { status: 400 });
    },
    websocket: {
      open(socket) {
        const { room, member, iceServers } = socket.data;
        const sockets = rooms.get(room) ?? new Set();
        rooms.set(room, sockets);
        sockets.add(socket);
        if (iceServers) socket.send(JSON.stringify({ type: "ice", iceServers }));
        join(roomFor(room), socket, member);
      },
      message(socket, message) {
        if (typeof message !== "string") return socket.close(4002, "Not a signaling message.");
        receive(roomFor(socket.data.room), socket, socket.data.member, message);
      },
      close(socket) {
        const { room, member } = socket.data;
        const sockets = rooms.get(room);
        sockets?.delete(socket);
        if (sockets?.size === 0) rooms.delete(room);
        leave(roomFor(room), socket, member);
      },
    },
  });
}

if (import.meta.main) {
  const server = serveSignal({
    port: Number(process.env.PORT ?? 0),
    hostname: process.env.HOST ?? "127.0.0.1",
    config: {
      CLERK_PUBLISHABLE_KEY: process.env.CLERK_PUBLISHABLE_KEY,
      ALLOWED_ORIGINS: process.env.ALLOWED_ORIGINS,
      TURN_KEY_ID: process.env.TURN_KEY_ID,
      TURN_KEY_API_TOKEN: process.env.TURN_KEY_API_TOKEN,
    },
  });
  console.log(`inkling signaling on ${server.url.href}`);
}
