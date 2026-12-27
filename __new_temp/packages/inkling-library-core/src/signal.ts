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

/** Our signaling service, used unless the user names their own. */
export const defaultSignalingUrl = "wss://inkling-signal.squidlee.workers.dev";

/** The hosted web app for each update channel, so a nightly desktop opens the nightly app. */
export const hostedAppUrls = {
  latest: "https://app.getinkling.dev/",
  nightly: "https://nightly.getinkling.dev/",
} as const;

const loopbackHosts = new Set(["127.0.0.1", "localhost", "[::1]"]);

/**
 * A signaling server address the user may choose: `wss:` anywhere, or `ws:` on this
 * computer for development. Anything else is null.
 */
export function signalingUrlOf(value: string) {
  try {
    const url = new URL(value.trim());
    if (url.username || url.password || url.search || url.hash) return null;
    if (url.protocol === "wss:" || (url.protocol === "ws:" && loopbackHosts.has(url.hostname)))
      return url.href.replace(/\/$/u, "");
    return null;
  } catch {
    return null;
  }
}

/**
 * The link that opens a library in the hosted app. Everything after `#` stays in the
 * browser, so neither the app's host nor the signaling server sees the key.
 */
export function remoteLink(appUrl: string, key: string, signalingUrl: string | null) {
  const hash = new URLSearchParams({ pair: key });
  if (signalingUrl && signalingUrl !== defaultSignalingUrl) hash.set("signal", signalingUrl);
  return `${appUrl}#${hash}`;
}

/** Reads a link's hash back into its key and signaling server, or null when it is not one. */
export function parseRemoteLink(hash: string) {
  const params = new URLSearchParams(hash.replace(/^#/u, ""));
  const key = params.get("pair");
  if (!key || !/^[\w-]{32,128}$/u.test(key)) return null;
  const signal = params.get("signal");
  const signalingUrl = signal === null ? defaultSignalingUrl : signalingUrlOf(signal);
  return signalingUrl ? { key, signalingUrl } : null;
}

/** The Frontend API host a Clerk publishable key names: `pk_<env>_` then base64 of `host$`. */
export function clerkFrontendApi(publishableKey: string) {
  const match = /^pk_(?:test|live)_([A-Za-z0-9+/=_-]+)$/u.exec(publishableKey);
  const payload = match?.[1];
  if (!payload) return null;
  try {
    const decoded = atob(payload.replaceAll("-", "+").replaceAll("_", "/"));
    return decoded.endsWith("$") && /^[\w.-]+$/u.test(decoded.slice(0, -1))
      ? decoded.slice(0, -1)
      : null;
  } catch {
    return null;
  }
}
