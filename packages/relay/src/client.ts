import { connect, type Socket } from "node:net";
import type { Duplex } from "node:stream";
import { createWebSocketStream, WebSocket } from "ws";
import { splice } from "./splice.ts";

export type TunnelStatus = "connecting" | "connected" | "refused";

const firstRetryMillis = 1_000;
const lastRetryMillis = 30_000;
// The relay pings every 30 seconds; two missed pings mean the tunnel is gone.
const silenceMillis = 75_000;
const handshakeTimeout = 15_000;

/**
 * Keeps a library reachable through a relay: dials out to the relay's control
 * server, and for each browser connection the relay announces, opens a stream
 * WebSocket and pipes it to the library's own TLS server at `target`. The bytes
 * are TLS end to end, so the relay only forwards them.
 */
export function connectTunnel({
  relayUrl,
  token,
  target,
  onStatus = () => {},
}: {
  /** The relay's control address, such as `wss://relay.example/`. */
  relayUrl: string;
  token: string;
  target: { host: string; port: number };
  onStatus?: (status: TunnelStatus) => void;
}) {
  const headers = { Authorization: `Bearer ${token}` };
  const base = relayUrl.endsWith("/") ? relayUrl : `${relayUrl}/`;
  const streams = new Set<{ local: Socket; remote: Duplex }>();
  let control: WebSocket | undefined;
  let retry: ReturnType<typeof setTimeout> | undefined;
  let delay = firstRetryMillis;
  let closed = false;

  const dial = () => {
    onStatus("connecting");
    const ws = new WebSocket(new URL("tunnel", base), { headers, handshakeTimeout });
    control = ws;
    let silence: ReturnType<typeof setTimeout> | undefined;
    const heard = () => {
      clearTimeout(silence);
      silence = setTimeout(() => ws.terminate(), silenceMillis);
    };
    ws.on("open", () => {
      delay = firstRetryMillis;
      heard();
      onStatus("connected");
    });
    ws.on("ping", heard);
    ws.on("message", (data) => {
      heard();
      let message: { type?: unknown; id?: unknown } | null;
      try {
        message = JSON.parse(String(data)) as typeof message;
      } catch {
        return;
      }
      if (
        message?.type === "open" &&
        typeof message.id === "string" &&
        /^[\w-]{22}$/.test(message.id)
      )
        open(message.id);
    });
    ws.on("unexpected-response", (_, response) => {
      // A token the relay does not know will not start working by retrying.
      if (response.statusCode === 401) {
        closed = true;
        onStatus("refused");
      }
      ws.terminate();
    });
    ws.on("error", () => {});
    ws.once("close", () => {
      clearTimeout(silence);
      if (closed) return;
      retry = setTimeout(dial, delay);
      delay = Math.min(delay * 2, lastRetryMillis);
    });
  };

  const open = (id: string) => {
    if (closed) return;
    const url = new URL(`stream/${id}`, base);
    const remote = createWebSocketStream(new WebSocket(url, { headers, handshakeTimeout }));
    const local = connect(target.port, target.host);
    const stream = { local, remote };
    streams.add(stream);
    splice(local, remote, () => streams.delete(stream));
  };

  dial();
  return {
    close() {
      closed = true;
      clearTimeout(retry);
      control?.terminate();
      for (const { local, remote } of streams) {
        local.destroy();
        remote.destroy();
      }
      streams.clear();
    },
  };
}
