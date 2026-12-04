import type { ToBrowser, ToLibrary } from "@inkling/contracts/signal";
import { admit, iceServersFor } from "./admit.ts";
import { clerkVerifier, originsOf, type SignalConfig, type Verifier } from "./auth.ts";
import { hasRoomForBrowser, join, leave, type Member, receive, type Room } from "./room.ts";

// The few Workers runtime types this file uses, so the package needs no global typings.
type HibernatingSocket = {
  readonly readyState: number;
  send(text: string): void;
  close(code?: number, reason?: string): void;
  serializeAttachment(value: Member | null): void;
  deserializeAttachment(): Member | null;
};
type State = {
  acceptWebSocket(socket: HibernatingSocket): void;
  getWebSockets(): HibernatingSocket[];
};
type Namespace = {
  idFromName(name: string): unknown;
  get(id: unknown): { fetch(request: Request): Promise<Response> };
};
type Env = SignalConfig & { ROOMS: Namespace };
declare const WebSocketPair: new () => { 0: HibernatingSocket; 1: HibernatingSocket };

let verifier: { key: string; origins: string; verify: Verifier } | undefined;
function verifierFor(env: Env) {
  if (!env.CLERK_PUBLISHABLE_KEY) return null;
  if (
    verifier?.key !== env.CLERK_PUBLISHABLE_KEY ||
    verifier.origins !== (env.ALLOWED_ORIGINS ?? "")
  )
    verifier = {
      key: env.CLERK_PUBLISHABLE_KEY,
      origins: env.ALLOWED_ORIGINS ?? "",
      verify: clerkVerifier(env.CLERK_PUBLISHABLE_KEY, originsOf(env)),
    };
  return verifier.verify;
}

export default {
  async fetch(request: Request, env: Env) {
    const admission = await admit(request, env, verifierFor(env));
    if (admission instanceof Response) return admission;
    const headers = new Headers(request.headers);
    headers.set("x-inkling-member", JSON.stringify(admission.member));
    if (admission.protocol) headers.set("x-inkling-protocol", admission.protocol);
    else headers.delete("x-inkling-protocol");
    const stub = env.ROOMS.get(env.ROOMS.idFromName(admission.room));
    return stub.fetch(new Request(request.url, { headers }));
  },
};

/**
 * One room: a library's computer and the browsers looking for it. Sockets hibernate
 * between messages, so each carries its member as an attachment rather than in memory.
 */
export class SignalRoom {
  readonly #state: State;
  readonly #env: Env;
  readonly #room: Room<HibernatingSocket>;

  constructor(state: State, env: Env) {
    this.#state = state;
    this.#env = env;
    this.#room = {
      // A replaced or closing socket stays listed until its close event; it is gone already.
      members: () =>
        state.getWebSockets().flatMap((socket) => {
          const member = socket.readyState === 1 ? socket.deserializeAttachment() : null;
          return member ? [[socket, member] as const] : [];
        }),
      send: (socket, message: ToLibrary | ToBrowser) => {
        try {
          socket.send(JSON.stringify(message));
        } catch {
          // A socket that closed mid-send is cleaned up by its close event.
        }
      },
      close: (socket, code, reason) => socket.close(code, reason),
    };
  }

  async fetch(request: Request) {
    const member = JSON.parse(request.headers.get("x-inkling-member") ?? "null") as Member;
    // Before joining, so a browser has its ICE servers before it hears the library is there.
    const iceServers = member.role === "browser" ? await iceServersFor(this.#env) : null;
    if (member.role === "browser" && !hasRoomForBrowser(this.#room))
      return new Response("Too many devices", { status: 429 });
    const pair = new WebSocketPair();
    const socket = pair[1];
    this.#state.acceptWebSocket(socket);
    socket.serializeAttachment(member);
    if (iceServers) this.#room.send(socket, { type: "ice", iceServers });
    join(this.#room, socket, member);
    const protocol = request.headers.get("x-inkling-protocol");
    return new Response(null, {
      status: 101,
      headers: protocol ? { "sec-websocket-protocol": protocol } : {},
      webSocket: pair[0],
    } as ResponseInit);
  }

  webSocketMessage(socket: HibernatingSocket, message: string | ArrayBuffer) {
    const member = socket.deserializeAttachment();
    if (!member) return;
    if (typeof message !== "string") return socket.close(4002, "Not a signaling message.");
    receive(this.#room, socket, member, message);
  }

  webSocketClose(socket: HibernatingSocket) {
    this.#gone(socket);
  }

  webSocketError(socket: HibernatingSocket) {
    this.#gone(socket);
  }

  #gone(socket: HibernatingSocket) {
    const member = socket.deserializeAttachment();
    if (!member) return;
    socket.serializeAttachment(null);
    leave(this.#room, socket, member);
  }
}
