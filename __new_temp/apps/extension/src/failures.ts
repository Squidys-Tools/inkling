import { ExtensionFailureReason } from "inkling-rpc";
import browser from "webextension-polyfill";
import { receiverUrl } from "./connection.ts";
import { reportFailuresViaConnectRpc } from "./transport.ts";

export type FailureReason = "refused" | "rejected" | "lost" | "not-connected" | "link-failed";

type StoredFailure = {
  reason: FailureReason;
  status?: number;
  at: number;
};

const FAILURES_KEY = "inkling.extensionFailures";
const MAX_STORED = 24;

function toPbReason(reason: FailureReason): ExtensionFailureReason {
  switch (reason) {
    case "refused":
      return ExtensionFailureReason.REFUSED;
    case "rejected":
      return ExtensionFailureReason.REJECTED;
    case "lost":
      return ExtensionFailureReason.LOST;
    case "not-connected":
      return ExtensionFailureReason.NOT_CONNECTED;
    case "link-failed":
      return ExtensionFailureReason.LINK_FAILED;
  }
}

export async function noteFailure(reason: FailureReason, status?: number): Promise<void> {
  const stored = await browser.storage.local.get(FAILURES_KEY);
  const list = Array.isArray(stored[FAILURES_KEY]) ? (stored[FAILURES_KEY] as StoredFailure[]) : [];
  const next = [...list, { reason, ...(status !== undefined ? { status } : {}), at: Date.now() }].slice(
    -MAX_STORED,
  );
  await browser.storage.local.set({ [FAILURES_KEY]: next });
}

export async function sendFailures(
  locate: () => Promise<{ state: "connected"; port: number; token: string } | { state: string }>,
): Promise<void> {
  const stored = await browser.storage.local.get(FAILURES_KEY);
  const list = Array.isArray(stored[FAILURES_KEY]) ? (stored[FAILURES_KEY] as StoredFailure[]) : [];
  if (list.length === 0) return;
  const receiver = await locate();
  if (receiver.state !== "connected" || !("port" in receiver) || !("token" in receiver)) return;
  await reportFailuresViaConnectRpc(
    receiverUrl(receiver.port),
    receiver.token,
    list.map((f) => ({
      url: "",
      reason: toPbReason(f.reason),
      status: f.status,
      at: f.at,
    })),
  );
  await browser.storage.local.remove(FAILURES_KEY);
}
