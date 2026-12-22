import {
  captureCompanionPort,
  captureReceiverPorts,
  type CapturePayloadV1,
} from "@inkling/contracts/capture";
import { tryParseHttpUrl } from "@inkling/ingestion/url";
import browser from "webextension-polyfill";
import {
  deliveryPortsToTry,
  isPairingToken,
  PORT_KEY,
  portsToTry,
  receiverUrl,
  TOKEN_KEY,
} from "./connection";
import { noteFailure, sendFailures } from "./failures";
import {
  CaptureResponseError,
  buildCaptureDeepLink,
  findReceiver,
  postPayloadToLoopback,
} from "./transport";

async function storedPairing() {
  const stored = await browser.storage.local.get([TOKEN_KEY, PORT_KEY]);
  const token = stored[TOKEN_KEY];
  return isPairingToken(token) ? { token, lastPort: stored[PORT_KEY] } : null;
}

async function findPairedReceiver(
  pairing: { token: string; lastPort: unknown },
  ports: readonly number[],
  rememberAppPort: boolean,
) {
  const found = await findReceiver(ports, pairing.token);
  if (found.state !== "connected") return found;
  // Only an app port is useful as next launch's first app probe; the fixed companion port is already first.
  if (
    rememberAppPort &&
    captureReceiverPorts.includes(found.port) &&
    found.port !== pairing.lastPort
  )
    await browser.storage.local.set({ [PORT_KEY]: found.port });
  return { ...found, token: pairing.token };
}

/** Where inkling can receive now: the companion first, then the app's own receiver. */
export async function locateReceiver() {
  const pairing = await storedPairing();
  if (!pairing) return { state: "unpaired" as const };
  return findPairedReceiver(pairing, deliveryPortsToTry(pairing.lastPort), true);
}

async function locateDesktopReceiver() {
  const pairing = await storedPairing();
  if (!pairing) return { state: "unpaired" as const };
  return findPairedReceiver(pairing, portsToTry(pairing.lastPort), true);
}

function captureErrorMessage(status: number) {
  if (status === 422) return "inkling can't save this address";
  return `inkling returned HTTP ${status}`;
}

const isPrivate = (url: string) => url !== "" && !tryParseHttpUrl(url);

// Windows hands an external-protocol link to the app only up to this length.
const maxWindowsLinkLength = 2048;

async function postToConnectedReceiver(
  receiver: { port: number; token: string },
  payload: CapturePayloadV1,
) {
  try {
    await postPayloadToLoopback(receiverUrl(receiver.port), receiver.token, payload);
    return true;
  } catch (error) {
    if (error instanceof CaptureResponseError) {
      await noteFailure("rejected", error.status);
      // A stale token or rate limit wrote nothing. A companion storage failure also wrote nothing,
      // so the app's own receiver can still save synchronously before the link fallback.
      if (
        error.status === 401 ||
        error.status === 429 ||
        (receiver.port === captureCompanionPort && error.status >= 500)
      )
        return false;
      throw new Error(captureErrorMessage(error.status), { cause: error });
    }
    // The receiver answered health but went away before the capture answered.
    await noteFailure("lost");
    return false;
  }
}

/**
 * Sends a capture to the companion or paired app, or through the `inkling://`
 * link when inkling is not connected or neither receiver answers. "saved" means
 * loopback accepted it; the companion may still queue it for the next launch.
 * "sent" means the link went out and the app saves it on arrival.
 */
export async function deliver(payload: CapturePayloadV1) {
  try {
    return await send(payload);
  } finally {
    void sendFailures(locateDesktopReceiver).catch(() => {});
  }
}

async function send(payload: CapturePayloadV1) {
  const receiver = await locateReceiver().catch(() => null);
  if (receiver?.state === "refused") await noteFailure("refused");
  let delivered = false;
  if (receiver?.state === "connected") delivered = await postToConnectedReceiver(receiver, payload);
  if (!delivered && receiver?.state === "connected" && receiver.port === captureCompanionPort) {
    const desktop = await locateDesktopReceiver().catch(() => null);
    if (desktop?.state === "connected") delivered = await postToConnectedReceiver(desktop, payload);
  }
  if (delivered) return "saved" as const;
  // The app drops a link to an address on the user's own network (apps/desktop/src/capture/web-url.ts).
  if ([payload.url, payload.kind === "image" ? payload.imageUrl : ""].some(isPrivate)) {
    await noteFailure("not-connected");
    throw new Error("open inkling and connect the extension to save from your own network");
  }
  const link = buildCaptureDeepLink(payload);
  if (link.length > maxWindowsLinkLength && navigator.userAgent.includes("Windows")) {
    await noteFailure("not-connected");
    throw new Error("open inkling and connect the extension to save something this long");
  }
  try {
    await browser.tabs.create({ url: link });
  } catch {
    await noteFailure("link-failed");
    throw new Error("open inkling once, then try again");
  }
  return "sent" as const;
}
