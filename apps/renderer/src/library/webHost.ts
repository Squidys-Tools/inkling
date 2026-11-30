import { desktop } from "../desktop.ts";

/**
 * True when a computer's inkling serves this page to a browser: a production build
 * with no desktop bridge. The preview and site builds keep their in-memory demo.
 */
export const servedByHost =
  desktop === undefined &&
  import.meta.env.PROD &&
  import.meta.env.MODE === "production" &&
  typeof location !== "undefined" &&
  /^https?:$/u.test(location.protocol);

const notPairedMessage =
  "Open the web access link from inkling on your computer to use this library here.";

const pairPrefix = "#pair=";
let pairingToken: string | undefined;

// main.tsx imports this module first, so the token leaves the hash before the hash
// router reads it as a route, and leaves history so the address bar does not keep it.
if (servedByHost && location.hash.startsWith(pairPrefix)) {
  pairingToken = location.hash.slice(pairPrefix.length);
  history.replaceState(null, "", `${location.pathname}${location.search}`);
}

/** Trades a pairing link's token for the host's cookie, or confirms an earlier one. */
export async function ensurePaired() {
  const token = pairingToken;
  pairingToken = undefined;
  if (token) {
    const paired = await fetch("/api/pair", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ token }),
    });
    if (paired.ok) return;
  }
  const session = await fetch("/api/session", { cache: "no-store" });
  if (!session.ok) throw new Error(notPairedMessage);
}

export const rpcUrl = () =>
  `${location.protocol === "https:" ? "wss:" : "ws:"}//${location.host}/rpc`;
