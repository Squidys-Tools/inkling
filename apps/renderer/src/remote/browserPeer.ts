import {
  type FromBrowser,
  type IceServer,
  signalProtocol,
  type ToBrowser,
} from "inkling-library-core/signal";
import { type AssetRequest, assetChannelLabel, requestAsset } from "./assetChannel.ts";
import { channelSocket, maxRemoteMessageBytes } from "./channel.ts";
import { roomFor } from "./keys.ts";
import { KeyRefused, type Peer, startPeer } from "./peer.ts";

export type RemoteStatus = "connecting" | "unreachable" | "offline" | "connected" | "refused";
export type RemoteSocket = ReturnType<typeof channelSocket>;

// Signaling reached the computer, yet this many attempts in a row failed: a network that
// blocks direct connections (cellular, many offices) fails every one without a relay.
const unreachableAfter = 2;

/**
 * The hosted app's way to a library: waits in the signaling room for the computer,
 * connects to it directly, and hands each trusted connection's RPC socket to
 * `onSocket`. A dropped connection is retried for as long as the page is open.
 */
export function connectRemote({
  key,
  signalingUrl,
  sessionToken,
  onSocket,
  onStatus,
}: {
  key: string;
  signalingUrl: string;
  sessionToken: () => Promise<string | null>;
  onSocket: (socket: RemoteSocket) => void;
  onStatus: (status: RemoteStatus, message?: string) => void;
}) {
  let signaling: WebSocket | undefined;
  let iceServers: IceServer[] = [];
  let libraryOnline = false;
  let peer: Peer | undefined;
  let trustedPeer: Peer | undefined;
  let attempt = 0;
  let peerAttempt = 0;
  let peerRetry: ReturnType<typeof setTimeout> | undefined;
  let refused = false;

  const retrying = () => (peerAttempt >= unreachableAfter ? "unreachable" : "connecting");

  const send = (message: FromBrowser) => {
    if (signaling?.readyState === WebSocket.OPEN) signaling.send(JSON.stringify(message));
  };

  function dropPeer(closing: Peer) {
    if (peer !== closing) return;
    peer = undefined;
    trustedPeer = undefined;
    closing.close();
    if (!libraryOnline) return onStatus("offline");
    clearTimeout(peerRetry);
    peerRetry = setTimeout(openPeer, Math.min(30_000, 500 * 2 ** peerAttempt++));
    onStatus(retrying());
  }

  function openPeer() {
    if (peer || !libraryOnline || refused) return;
    const next = startPeer({
      role: "browser",
      pairingKey: key,
      iceServers,
      send: (data) => send({ type: "signal", data }),
    });
    peer = next;
    onStatus(retrying());
    next.trusted.then(
      () => {
        if (peer !== next) return;
        peerAttempt = 0;
        trustedPeer = next;
        const socket = channelSocket(next.rpc, maxRemoteMessageBytes);
        socket.addEventListener("close", () => dropPeer(next));
        onStatus("connected");
        onSocket(socket);
      },
      (cause: unknown) => {
        if (peer !== next) return;
        if (!(cause instanceof KeyRefused)) return dropPeer(next);
        // Another key will not appear by retrying, so this page stops looking.
        refused = true;
        peer = undefined;
        next.close();
        signaling?.close();
        onStatus("refused");
      },
    );
    next.connection.addEventListener("connectionstatechange", () => {
      const state = next.connection.connectionState;
      if (state === "failed" || state === "closed") dropPeer(next);
    });
    void next.offer().catch(() => dropPeer(next));
  }

  function onSignal(message: ToBrowser) {
    if (refused) return;
    if (message.type === "ice") {
      iceServers = message.iceServers;
      return;
    }
    if (message.type === "library") {
      libraryOnline = message.online;
      if (!message.online) {
        // Already-connected peers do not need signaling; only a pending one starts over.
        if (peer && !trustedPeer) dropPeer(peer);
        else if (!peer) onStatus("offline");
        return;
      }
      peerAttempt = 0;
      // The computer came back, perhaps restarted: a peer still waiting for it is stale.
      if (peer && !trustedPeer) {
        const stale = peer;
        peer = undefined;
        stale.close();
      }
      return openPeer();
    }
    const target = peer;
    void target?.receive(message.data).catch(() => dropPeer(target));
  }

  const retrySignaling = () => {
    if (!refused)
      setTimeout(() => void connectSignaling(), Math.min(60_000, 1_000 * 2 ** attempt++));
  };

  async function connectSignaling() {
    let token: string | null;
    try {
      token = await sessionToken();
    } catch {
      if (!trustedPeer && !refused) onStatus("offline");
      return retrySignaling();
    }
    const room = await roomFor(key);
    if (refused) return;
    const socket = new WebSocket(
      `${signalingUrl}/rooms/${room}?role=browser`,
      token ? [signalProtocol, token] : [signalProtocol],
    );
    signaling = socket;
    let opened = false;
    socket.addEventListener("open", () => {
      opened = true;
      attempt = 0;
    });
    socket.addEventListener("message", ({ data }) => {
      try {
        onSignal(JSON.parse(String(data)) as ToBrowser);
      } catch {
        // Only the server relays these; a malformed one is dropped.
      }
    });
    socket.addEventListener("close", () => {
      if (signaling !== socket) return;
      signaling = undefined;
      // Whether the computer is still there is unknown until signaling answers again.
      libraryOnline = false;
      clearTimeout(peerRetry);
      if (refused) return;
      if (!trustedPeer) onStatus(opened ? "connecting" : "offline");
      retrySignaling();
    });
  }

  void connectSignaling().catch(() => onStatus("offline"));

  return {
    /** A library asset from the connected computer, or null while there is none. */
    fetchAsset(request: AssetRequest) {
      if (!trustedPeer) return null;
      return requestAsset(trustedPeer.connection.createDataChannel(assetChannelLabel), request);
    },
  };
}
