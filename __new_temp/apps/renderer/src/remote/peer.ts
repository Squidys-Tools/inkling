import type { IceServer, SignalData } from "inkling-library-core/signal";
import { checkProof, fingerprintOf, type PeerRole, proveKey } from "./keys.ts";

// Both ends create these with fixed ids, so neither waits on the other to announce them.
const authChannelId = 0;
const rpcChannelId = 1;
const proofTimeoutMillis = 15_000;

/** The other end answered, but not with this library's key: retrying will not help. */
export class KeyRefused extends Error {
  constructor() {
    super("The other end does not hold this library's key.");
  }
}

/**
 * One WebRTC connection between a browser (which offers) and the computer that keeps
 * the library (which answers). `trusted` settles once each end has proven it holds
 * the pairing key for the DTLS fingerprints both see; nothing else is used before.
 */
export function startPeer({
  role,
  pairingKey,
  iceServers,
  send,
}: {
  role: PeerRole;
  pairingKey: string;
  iceServers: IceServer[];
  send: (data: SignalData) => void;
}) {
  const connection = new RTCPeerConnection({ iceServers });
  // The other end admits a connection on its offer, so this end's candidates wait until its
  // description has gone out; a closed connection sends nothing into its replacement's handshake.
  let described = false;
  const early: SignalData[] = [];
  const signal = (data: SignalData) => {
    if (connection.signalingState === "closed") return;
    if (described || "description" in data) send(data);
    else early.push(data);
    if ("description" in data) {
      described = true;
      for (const held of early.splice(0)) send(held);
    }
  };
  const auth = connection.createDataChannel("auth", { negotiated: true, id: authChannelId });
  const rpc = connection.createDataChannel("rpc", { negotiated: true, id: rpcChannelId });
  const waitingCandidates: RTCIceCandidateInit[] = [];
  const other: PeerRole = role === "browser" ? "library" : "browser";

  connection.addEventListener("icecandidate", ({ candidate }) => {
    if (candidate)
      signal({
        candidate: {
          candidate: candidate.candidate,
          sdpMid: candidate.sdpMid,
          sdpMLineIndex: candidate.sdpMLineIndex,
        },
      });
  });

  const trusted = new Promise<void>((resolve, reject) => {
    const timer = setTimeout(
      () => reject(new Error("The other end never proved its key.")),
      proofTimeoutMillis,
    );
    const fail = (error: unknown) => {
      clearTimeout(timer);
      reject(error);
    };
    const fingerprints = () => {
      const ours = fingerprintOf(connection.localDescription?.sdp);
      const theirs = fingerprintOf(connection.remoteDescription?.sdp);
      if (!ours || !theirs) throw new Error("A description carried no DTLS fingerprint.");
      return { ours, theirs };
    };
    const prove = () =>
      Promise.resolve()
        .then(() => {
          const { ours, theirs } = fingerprints();
          return proveKey(pairingKey, role, ours, theirs);
        })
        .then((proof) => auth.send(proof));
    // The browser proves first. The library answers only after `trusted` resolves, so its
    // handlers are already listening on `rpc` when the browser's first message arrives.
    if (role === "browser") auth.addEventListener("open", () => void prove().catch(fail));
    auth.addEventListener("message", ({ data }) => {
      if (typeof data !== "string") return fail(new Error("A proof was not text."));
      void Promise.resolve()
        .then(() => {
          const { ours, theirs } = fingerprints();
          return checkProof(pairingKey, other, data, theirs, ours);
        })
        .then((valid) => {
          if (!valid) throw new KeyRefused();
          clearTimeout(timer);
          resolve();
          if (role === "library") return prove();
        })
        .catch(fail);
    });
    connection.addEventListener("connectionstatechange", () => {
      if (connection.connectionState === "failed" || connection.connectionState === "closed")
        fail(new Error("The connection closed before both ends were trusted."));
    });
  });
  trusted.catch(() => connection.close());

  async function receive(data: SignalData) {
    if ("description" in data) {
      // One exchange per connection: a later one could swap the certificate both ends proved.
      if (
        connection.remoteDescription ||
        data.description.type !== (role === "library" ? "offer" : "answer")
      )
        throw new Error("The other end sent an unexpected description.");
      await connection.setRemoteDescription(data.description);
      for (const candidate of waitingCandidates.splice(0))
        await connection.addIceCandidate(candidate);
      if (data.description.type === "offer") {
        await connection.setLocalDescription(await connection.createAnswer());
        const answer = connection.localDescription;
        if (answer) signal({ description: { type: "answer", sdp: answer.sdp } });
      }
      return;
    }
    // A candidate can arrive before the description it belongs to.
    if (connection.remoteDescription) await connection.addIceCandidate(data.candidate);
    else waitingCandidates.push(data.candidate);
  }

  async function offer() {
    await connection.setLocalDescription(await connection.createOffer());
    const description = connection.localDescription;
    if (description) signal({ description: { type: "offer", sdp: description.sdp } });
  }

  return { connection, rpc, trusted, receive, offer, close: () => connection.close() };
}

export type Peer = ReturnType<typeof startPeer>;
