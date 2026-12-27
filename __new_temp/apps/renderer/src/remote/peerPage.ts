import type { FromLibrary, IceServer, SignalData, ToLibrary } from "inkling-library-core/signal";
import { assetChannelLabel, serveAsset } from "./assetChannel.ts";
import { channelSocket, maxRemoteMessageBytes } from "./channel.ts";
import { roomFor } from "./keys.ts";
import { type Peer, startPeer } from "./peer.ts";

/**
 * The computer's end of remote access, in a hidden window main opens on web access.
 * It waits in the signaling room for browsers, and gives each one that proves the
 * pairing key the library's RPC and assets, as web access gives a paired browser.
 */

const iceServers: IceServer[] = [{ urls: "stun:stun.cloudflare.com:3478" }];
const params = new URLSearchParams(location.hash.slice(1));
history.replaceState(null, "", location.pathname);
const key = params.get("pair") ?? "";
const signalingUrl = params.get("signal") ?? "";

// Main reads this title; it is the only way a page without a preload can report.
const report = (status: "connecting" | "online" | "unpaired" | "error", message?: string) => {
  document.title = `inkling-peer:${status}${message ? `:${message}` : ""}`;
};

const peers = new Map<string, Peer>();
let signaling: WebSocket | undefined;

function send(peer: string, data: SignalData) {
  if (signaling?.readyState === WebSocket.OPEN)
    signaling.send(JSON.stringify({ type: "signal", peer, data } satisfies FromLibrary));
}

/** Passes the RPC channel to web access's own socket, both ways, until either closes. */
function bridgeRpc(peer: Peer) {
  const remote = channelSocket(peer.rpc, maxRemoteMessageBytes);
  const local = new WebSocket(`ws://${location.host}/rpc`);
  const waiting: string[] = [];
  remote.addEventListener("message", (event: { data: string }) => {
    if (local.readyState === WebSocket.OPEN) local.send(event.data);
    else waiting.push(event.data);
  });
  local.addEventListener("open", () => {
    for (const message of waiting.splice(0)) local.send(message);
  });
  local.addEventListener("message", ({ data }) => remote.send(String(data)));
  local.addEventListener("close", ({ code }) => {
    // Web access's key was reset: main opens this page again with the new one.
    if (code === 4401) report("unpaired");
    peer.close();
  });
  remote.addEventListener("close", () => local.close());
}

function admit(id: string) {
  peers.get(id)?.close();
  const peer = startPeer({
    role: "library",
    pairingKey: key,
    iceServers,
    send: (data) => send(id, data),
  });
  peers.set(id, peer);
  let trusted = false;
  peer.connection.addEventListener("datachannel", ({ channel }) => {
    if (!trusted || channel.label !== assetChannelLabel) return channel.close();
    void serveAsset(channel);
  });
  peer.trusted.then(
    () => {
      trusted = true;
      console.info("a browser connected directly");
      bridgeRpc(peer);
    },
    (cause: unknown) => {
      console.warn(`a browser could not connect: ${String(cause)}`);
      if (peers.get(id) === peer) peers.delete(id);
    },
  );
  peer.connection.addEventListener("connectionstatechange", () => {
    const state = peer.connection.connectionState;
    if (trusted && state === "failed") console.warn("a direct connection to a browser was lost");
    if ((state === "failed" || state === "closed") && peers.get(id) === peer) {
      peers.delete(id);
      peer.close();
    }
  });
}

function onSignal(message: ToLibrary) {
  if (message.type === "joined") return;
  if (message.type === "left") {
    // A browser that leaves signaling may still be connected directly; it closes its own peer.
    const peer = peers.get(message.peer);
    if (peer && peer.connection.connectionState !== "connected") {
      peers.delete(message.peer);
      peer.close();
    }
    return;
  }
  // Each offer starts a connection: a browser whose last one failed offers again.
  if ("description" in message.data && message.data.description.type === "offer")
    admit(message.peer);
  const target = peers.get(message.peer);
  void target?.receive(message.data).catch(() => target.close());
}

let attempt = 0;
async function connectSignaling() {
  report("connecting");
  const socket = new WebSocket(`${signalingUrl}/rooms/${await roomFor(key)}?role=library`);
  signaling = socket;
  socket.addEventListener("open", () => {
    attempt = 0;
    report("online");
  });
  socket.addEventListener("message", ({ data }) => {
    try {
      onSignal(JSON.parse(String(data)) as ToLibrary);
    } catch {
      // The server only relays; a message it garbled is dropped.
    }
  });
  socket.addEventListener("close", ({ code }) => {
    if (signaling !== socket) return;
    signaling = undefined;
    // 4000: another copy of this library took the room, as after a restart elsewhere.
    if (code === 4000) return report("error", "Another inkling is using this library's link.");
    console.warn(`the signaling server closed the connection (${code}); trying again`);
    report("connecting");
    setTimeout(() => void connectSignaling(), Math.min(60_000, 1_000 * 2 ** attempt++));
  });
}

async function start() {
  if (!key || !signalingUrl)
    return report("error", "The remote access page opened without its key.");
  const paired = await fetch("/api/pair", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ token: key }),
  });
  if (!paired.ok)
    return report(paired.status === 401 ? "unpaired" : "error", `Pairing: ${paired.status}`);
  await connectSignaling();
}

start().catch((cause: unknown) =>
  report("error", cause instanceof Error ? cause.message : String(cause)),
);
