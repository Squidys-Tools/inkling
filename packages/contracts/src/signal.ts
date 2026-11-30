/**
 * The signaling protocol: how a browser and the computer that keeps a library find
 * each other before they talk directly over WebRTC. A room's id is a hash of the
 * pairing link's key, so the server never learns the key, and it only passes these
 * messages along; the peers check each other's DTLS fingerprints with the key itself.
 */

/** One step of the WebRTC handshake, passed through the server untouched. */
export type SignalData =
  | { description: { type: "offer" | "answer"; sdp: string } }
  | { candidate: { candidate: string; sdpMid?: string | null; sdpMLineIndex?: number | null } };

/** What the computer that keeps the library hears from the server. */
export type ToLibrary =
  | { type: "joined"; peer: string }
  | { type: "left"; peer: string }
  | { type: "signal"; peer: string; data: SignalData };

/** What the computer that keeps the library tells the server. */
export type FromLibrary = { type: "signal"; peer: string; data: SignalData };

/** What a browser hears from the server. */
export type ToBrowser =
  | { type: "ice"; iceServers: IceServer[] }
  | { type: "library"; online: boolean }
  | { type: "signal"; data: SignalData };

/** What a browser tells the server. */
export type FromBrowser = { type: "signal"; data: SignalData };

export type IceServer = { urls: string | string[]; username?: string; credential?: string };

/** The subprotocol a browser offers first; a Clerk session token follows it as the second. */
export const signalProtocol = "inkling-signal";

/** A room id: 43 base64url characters, the SHA-256 of the pairing key. */
export const roomIdPattern = /^[\w-]{43}$/u;

/** A signaling message larger than this is dropped: SDP and ICE candidates are a few kilobytes. */
export const maxSignalBytes = 64 * 1024;

export function parseSignalData(value: unknown): SignalData | null {
  if (typeof value !== "object" || value === null) return null;
  const { description, candidate } = value as { description?: unknown; candidate?: unknown };
  if (typeof description === "object" && description !== null) {
    const { type, sdp } = description as { type?: unknown; sdp?: unknown };
    if ((type === "offer" || type === "answer") && typeof sdp === "string")
      return { description: { type, sdp } };
  }
  if (typeof candidate === "object" && candidate !== null) {
    const { candidate: line, sdpMid, sdpMLineIndex } = candidate as Record<string, unknown>;
    if (typeof line !== "string") return null;
    return {
      candidate: {
        candidate: line,
        sdpMid: typeof sdpMid === "string" ? sdpMid : null,
        sdpMLineIndex: typeof sdpMLineIndex === "number" ? sdpMLineIndex : null,
      },
    };
  }
  return null;
}
