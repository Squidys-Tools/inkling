import { type IceServer, roomIdPattern, signalProtocol } from "@inkling/contracts/signal";
import { originsOf, type SignalConfig, type Verifier } from "./auth.ts";
import type { Member } from "./room.ts";

export type Admission = { room: string; member: Member; protocol: string | null };

/**
 * Decides whether a socket request may join a room. The library's computer needs only
 * the room id, a hash of its own pairing key. A browser must come from an allowed
 * origin and, when the host uses Clerk, carry a session token as its second subprotocol.
 */
export async function admit(
  request: Request,
  config: SignalConfig,
  verify: Verifier | null,
): Promise<Admission | Response> {
  const url = new URL(request.url);
  const room = /^\/rooms\/([^/]+)$/u.exec(url.pathname)?.[1];
  if (!room || !roomIdPattern.test(room)) return new Response("Not found", { status: 404 });
  if (request.headers.get("upgrade")?.toLowerCase() !== "websocket")
    return new Response("Expected a WebSocket", { status: 426 });
  const role = url.searchParams.get("role");
  if (role === "library") return { room, member: { role: "library" }, protocol: null };
  if (role !== "browser") return new Response("Unknown role", { status: 400 });

  const origins = originsOf(config);
  const origin = request.headers.get("origin");
  if (origins.length > 0 && (!origin || !origins.includes(origin)))
    return new Response("Forbidden", { status: 403 });
  const protocols = (request.headers.get("sec-websocket-protocol") ?? "")
    .split(",")
    .map((value) => value.trim());
  const protocol = protocols[0] === signalProtocol ? signalProtocol : null;
  if (verify && !(await verify(protocols[1] || null)))
    return new Response("Sign in first", { status: 401 });
  return { room, member: { role: "browser", peer: crypto.randomUUID() }, protocol };
}

const stun: IceServer[] = [{ urls: "stun:stun.cloudflare.com:3478" }];

/**
 * STUN for everyone, plus short-lived Cloudflare TURN credentials when the host has a
 * TURN key, for the browsers whose networks block a direct connection.
 */
export async function iceServersFor(config: SignalConfig, fetcher: typeof fetch = fetch) {
  if (!config.TURN_KEY_ID || !config.TURN_KEY_API_TOKEN) return stun;
  try {
    const response = await fetcher(
      `https://rtc.live.cloudflare.com/v1/turn/keys/${config.TURN_KEY_ID}/credentials/generate-ice-servers`,
      {
        method: "POST",
        headers: {
          authorization: `Bearer ${config.TURN_KEY_API_TOKEN}`,
          "content-type": "application/json",
        },
        body: JSON.stringify({ ttl: 6 * 60 * 60 }),
      },
    );
    if (!response.ok) return stun;
    const { iceServers } = (await response.json()) as { iceServers?: IceServer[] };
    // Browsers refuse port 53, and Cloudflare lists it for other clients.
    return (iceServers ?? []).map((server) => ({
      ...server,
      urls: [server.urls].flat().filter((url) => !/:53(?:\?|$)/u.test(url)),
    }));
  } catch {
    return stun;
  }
}
