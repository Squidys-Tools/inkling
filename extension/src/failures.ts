import {
  extensionFailuresPath,
  type ExtensionFailure,
  maxExtensionFailures,
} from "@inkling/contracts/capture";
import browser from "webextension-polyfill";
import { receiverUrl } from "./connection";

const FAILURES_KEY = "inkling.failures";

async function noted(): Promise<ExtensionFailure[]> {
  const stored = await browser.storage.local.get(FAILURES_KEY);
  const failures = stored[FAILURES_KEY];
  return Array.isArray(failures) ? (failures as ExtensionFailure[]) : [];
}

/**
 * Remembers that a save went wrong and how, never what was being saved, until the app can take it
 * into its log. A save goes on whether or not this works.
 */
export async function noteFailure(reason: ExtensionFailure["reason"], status?: number) {
  const failure: ExtensionFailure = {
    at: Date.now(),
    reason,
    ...(status !== undefined && { status }),
  };
  try {
    const failures = [...(await noted()), failure].slice(-maxExtensionFailures);
    await browser.storage.local.set({ [FAILURES_KEY]: failures });
  } catch {}
}

/** Hands what was noted to the app on this computer, once it answers. */
export async function sendFailures(
  locateApp: () => Promise<{ state: string; port?: number; token?: string }>,
) {
  const failures = await noted();
  if (failures.length === 0) return;
  const app = await locateApp();
  if (app.state !== "connected" || !app.port || !app.token) return;
  const response = await fetch(`${receiverUrl(app.port)}${extensionFailuresPath}`, {
    method: "POST",
    headers: { "content-type": "application/json", authorization: `Bearer ${app.token}` },
    body: JSON.stringify({ version: 1, failures }),
  });
  if (response.ok) await browser.storage.local.set({ [FAILURES_KEY]: [] });
}
