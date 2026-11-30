import { signalingUrlOf } from "@inkling/contracts/signal";

export type Preferences = { enabled: boolean; signalingUrl: string | null };

/** The peer page reports through its title, the one channel a page without a preload has. */
const peerTitlePrefix = "inkling-peer:";
type PeerStatus = "connecting" | "online" | "unpaired" | "error";

export function peerStatusOf(title: string): { status: PeerStatus; message: string | null } | null {
  if (!title.startsWith(peerTitlePrefix)) return null;
  const [status, ...rest] = title.slice(peerTitlePrefix.length).split(":");
  if (status !== "connecting" && status !== "online" && status !== "unpaired" && status !== "error")
    return null;
  return { status, message: rest.join(":") || null };
}

export function readPreferences(text: string | null): Preferences {
  try {
    const value = JSON.parse(text ?? "null") as Partial<Preferences> | null;
    const signalingUrl =
      typeof value?.signalingUrl === "string" ? signalingUrlOf(value.signalingUrl) : null;
    return { enabled: value?.enabled === true, signalingUrl };
  } catch {
    return { enabled: false, signalingUrl: null };
  }
}

/** The web access link's origin and pairing key, which the peer page and the hosted link reuse. */
export function webAccessParts(url: string | null) {
  if (!url) return null;
  const parsed = new URL(url);
  const key = new URLSearchParams(parsed.hash.slice(1)).get("pair");
  return key ? { origin: parsed.origin, key } : null;
}
