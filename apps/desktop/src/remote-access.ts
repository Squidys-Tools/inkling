import type { RemoteAccess, UpdateChannel } from "@inkling/contracts/desktop";
import {
  defaultSignalingUrl,
  hostedAppUrls,
  remoteLink,
  signalingUrlOf,
} from "@inkling/contracts/signal";
import { BrowserWindow } from "electron";
import { mkdir, readFile, rename, rm, writeFile } from "node:fs/promises";
import { dirname } from "node:path";
import type { LibraryClient } from "./library-client.ts";

type Preferences = { enabled: boolean; signalingUrl: string | null };

/** The peer page reports through its title, the one channel a page without a preload has. */
export const peerTitlePrefix = "inkling-peer:";
export type PeerStatus = "connecting" | "online" | "unpaired" | "error";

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

/**
 * Keeps this library reachable from the hosted app while the user has it on: a
 * hidden window holds the signaling connection and the WebRTC peers, and talks to the
 * library through web access like any paired browser.
 */
export function createRemoteAccess({
  preferencesPath,
  library,
  updateChannel,
  onChange,
}: {
  preferencesPath: string;
  library: () => Promise<LibraryClient>;
  updateChannel: () => Promise<UpdateChannel>;
  onChange: (state: RemoteAccess) => void;
}) {
  const loaded = readFile(preferencesPath, "utf8").then(readPreferences, () =>
    readPreferences(null),
  );
  let preferences: Preferences = { enabled: false, signalingUrl: null };
  let status: RemoteAccess["status"] = "off";
  let message: string | null = null;
  let linkParts: { key: string; signalingUrl: string } | null = null;
  let channel: UpdateChannel = "latest";
  let window: BrowserWindow | undefined;
  let reopened = false;

  const state = (): RemoteAccess => ({
    enabled: preferences.enabled,
    signalingUrl: preferences.signalingUrl,
    status,
    link:
      preferences.enabled && linkParts
        ? remoteLink(
            process.env.INKLING_HOSTED_APP_URL || hostedAppUrls[channel],
            linkParts.key,
            linkParts.signalingUrl,
          )
        : null,
    message,
  });
  const report = (next: RemoteAccess["status"], nextMessage: string | null = null) => {
    status = next;
    message = nextMessage;
    onChange(state());
  };

  async function save() {
    await mkdir(dirname(preferencesPath), { recursive: true });
    const temporary = `${preferencesPath}.${process.pid}.tmp`;
    try {
      await writeFile(temporary, JSON.stringify(preferences) + "\n", { mode: 0o600 });
      await rename(temporary, preferencesPath);
    } finally {
      await rm(temporary, { force: true });
    }
  }

  function close() {
    const closing = window;
    window = undefined;
    if (closing && !closing.isDestroyed()) closing.destroy();
  }

  async function open() {
    close();
    const access = await (await library()).setWebAccess({ enabled: true });
    const parts = webAccessParts(access.url);
    if (!parts) return report("error", access.error ?? "Web access could not start.");
    const signalingUrl =
      preferences.signalingUrl ??
      signalingUrlOf(process.env.INKLING_SIGNALING_URL ?? "") ??
      defaultSignalingUrl;
    linkParts = { key: parts.key, signalingUrl };
    channel = await updateChannel();
    report("connecting");

    const peer = new BrowserWindow({
      show: false,
      webPreferences: {
        // In memory, apart from the main window: it holds only web access's cookie.
        partition: "inkling-remote",
        sandbox: true,
        contextIsolation: true,
        nodeIntegration: false,
        // A hidden window's timers are throttled, which stalls ICE and keepalives.
        backgroundThrottling: false,
      },
    });
    window = peer;
    peer.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
    peer.webContents.on("will-navigate", (event) => event.preventDefault());
    peer.webContents.on("page-title-updated", (_event, title) => {
      if (window !== peer) return;
      const reported = peerStatusOf(title);
      if (!reported) return;
      if (reported.status === "unpaired") {
        // Web access's key changed: open again with the new one, once.
        if (reopened) return report("error", "This library's pairing key was refused.");
        reopened = true;
        return void serial(open);
      }
      if (reported.status === "online") reopened = false;
      report(reported.status, reported.message);
    });
    peer.webContents.on("render-process-gone", () => {
      if (window === peer) report("error", "The connection stopped. Turn it off and on to retry.");
    });
    const hash = new URLSearchParams({ pair: parts.key, signal: signalingUrl });
    await peer.loadURL(`${parts.origin}/peer.html#${hash}`);
  }

  const fail = (cause: unknown) =>
    report("error", cause instanceof Error ? cause.message : String(cause));

  let queue = Promise.resolve();
  const serial = (change: () => Promise<void>) => {
    const run = queue.then(change).catch(fail);
    queue = run;
    return run.then(state);
  };

  const ready = serial(async () => {
    preferences = await loaded;
    if (preferences.enabled) await open();
  });

  return {
    state: () => ready.then(state),
    set: (change: { enabled: boolean; signalingUrl: string | null }) => {
      const signalingUrl =
        change.signalingUrl === null ? null : signalingUrlOf(change.signalingUrl);
      if (change.signalingUrl !== null && signalingUrl === null)
        return Promise.reject(new Error("A signaling server address starts with wss://."));
      return serial(async () => {
        preferences = { enabled: change.enabled, signalingUrl };
        await save();
        reopened = false;
        if (!preferences.enabled) {
          close();
          linkParts = null;
          return report("off");
        }
        await open();
      });
    },
    /** A changed update channel changes which hosted app the link opens. */
    channelChanged: (next: UpdateChannel) => {
      if (next === channel) return;
      channel = next;
      onChange(state());
    },
    stop: () => serial(async () => close()),
  };
}
