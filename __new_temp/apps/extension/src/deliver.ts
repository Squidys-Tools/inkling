import { isWebUrl } from "inkling-library-core/web/url";
import browser from "webextension-polyfill";
import {
  captureCompanionPort,
  captureReceiverPorts,
  deliveryPortsToTry,
  isPairingToken,
  PORT_KEY,
  portsToTry,
  receiverUrl,
  TOKEN_KEY,
} from "./connection.ts";
import { noteFailure, sendFailures } from "./failures.ts";
import {
  buildCaptureDeepLink,
  CaptureResponseError,
  type ExtensionCapturePayload,
  findReceiver,
  postPayloadViaConnectRpc,
} from "./transport.ts";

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
  if (
    rememberAppPort &&
    (captureReceiverPorts as readonly number[]).includes(found.port) &&
    found.port !== pairing.lastPort
  ) {
    await browser.storage.local.set({ [PORT_KEY]: found.port });
  }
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

const isPrivate = (url: string) => url !== "" && !isWebUrl(url);

const maxWindowsLinkLength = 2048;

async function postToConnectedReceiver(
  receiver: { port: number; token: string },
  payload: ExtensionCapturePayload,
) {
  try {
    await postPayloadViaConnectRpc(receiverUrl(receiver.port), receiver.token, payload);
    return true;
  } catch (error) {
    if (error instanceof CaptureResponseError) {
      await noteFailure("rejected", error.status);
      if (
        error.status === 401 ||
        error.status === 429 ||
        (receiver.port === captureCompanionPort && error.status >= 500)
      ) {
        return false;
      }
      throw new Error(captureErrorMessage(error.status), { cause: error });
    }
    await noteFailure("lost");
    return false;
  }
}

export async function deliver(payload: ExtensionCapturePayload) {
  try {
    return await send(payload);
  } finally {
    void sendFailures(locateDesktopReceiver).catch(() => {});
  }
}

async function send(payload: ExtensionCapturePayload) {
  const receiver = await locateReceiver().catch(() => null);
  if (receiver?.state === "refused") await noteFailure("refused");
  let delivered = false;
  if (receiver?.state === "connected") delivered = await postToConnectedReceiver(receiver, payload);
  if (!delivered && receiver?.state === "connected" && receiver.port === captureCompanionPort) {
    const desktop = await locateDesktopReceiver().catch(() => null);
    if (desktop?.state === "connected") delivered = await postToConnectedReceiver(desktop, payload);
  }
  if (delivered) return "saved" as const;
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
