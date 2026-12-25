import { type desktopOnlyRpcs, LibraryRpcs, WebLibraryRpcs } from "@inkling/contracts";
import { libraryPortMessage } from "@inkling/contracts/desktop";
import { layerPlatform } from "@inkling/rpc-electron/client-renderer";
import { layerWebSocket } from "@inkling/rpc-electron/client-websocket";
import { connect, connectWith, type PromiseClient } from "@inkling/rpc-electron/promise-client";
import type { RpcGroup } from "effect/rpc";
import { desktop } from "../desktop.ts";
import type { RemoteSocket } from "../remote/browserPeer.ts";
import { hosted, startHosted } from "../remote/hosted.ts";
import { createReconnectingClient } from "./reconnecting.ts";
import { ensurePaired, rpcUrl, servedByHost } from "./webHost.ts";

type Rpcs = RpcGroup.Rpcs<typeof LibraryRpcs>;
export type LibraryClient = PromiseClient<Rpcs>;

type Listener = (client: LibraryClient) => void;

// Main sends a new port whenever the library process restarts.
const library = desktop
  ? createReconnectingClient<LibraryClient, MessagePort>({
      open: (port) => connect(LibraryRpcs, layerPlatform(port)),
      requestPort: () => desktop?.connectLibrary(),
    })
  : undefined;

if (library)
  window.addEventListener("message", (event) => {
    if (event.source !== window || event.data !== libraryPortMessage) return;
    const [port] = event.ports;
    if (port) void library.receivePort(port);
  });

const onlyOnComputer = () =>
  Promise.reject(new Error("This works only in the inkling app on your computer."));
const desktopOnly = {
  saveScreenshot: onlyOnComputer,
  waitForIdleJobs: onlyOnComputer,
  exportLibrary: onlyOnComputer,
  importLibrary: onlyOnComputer,
  webAccess: onlyOnComputer,
  setWebAccess: onlyOnComputer,
  resetWebAccess: onlyOnComputer,
  agentAccess: onlyOnComputer,
  setAgentAccess: onlyOnComputer,
} satisfies Pick<LibraryClient, (typeof desktopOnlyRpcs)[number]>;

/**
 * A browser served by a computer's inkling talks to it over one WebSocket at a time.
 * A dropped socket is a library restart to the rest of the renderer: calls in flight
 * fail, the next socket replaces the client, and `onReconnect` listeners refetch.
 */
function createWebLibrary() {
  let attempt = 0;
  const dial = () => {
    const socket = new WebSocket(rpcUrl());
    let opened = false;
    socket.addEventListener("open", () => {
      opened = true;
      attempt = 0;
      void web.receivePort(socket);
    });
    socket.addEventListener("close", (event) => {
      // Signed out, by a new pairing link: reloading shows the pairing message.
      if (event.code === 4401) return location.reload();
      const retry = () => void setTimeout(dial, Math.min(30_000, 1_000 * 2 ** attempt++));
      if (opened) return retry();
      // Refused before it opened: signed out reloads, a computer that is off is retried.
      fetch("/api/session", { cache: "no-store" }).then(
        (session) => (session.status === 401 ? location.reload() : retry()),
        retry,
      );
    });
  };
  const web = createReconnectingClient<LibraryClient, WebSocket>({
    open: async (socket) => {
      const opened = await connectWith(WebLibraryRpcs, layerWebSocket(socket));
      return { client: { ...opened.client, ...desktopOnly }, close: opened.close };
    },
    requestPort: () => {},
  });
  const paired = ensurePaired().then(dial);
  return {
    client: () => paired.then(web.client),
    onReconnect: web.onReconnect,
  };
}

/**
 * The hosted app reaches the computer over WebRTC: each trusted connection's RPC
 * channel stands in for web access's WebSocket, and a dropped one is a restart.
 */
function createHostedLibrary() {
  const remote = createReconnectingClient<LibraryClient, RemoteSocket>({
    open: async (socket) => {
      const opened = await connectWith(WebLibraryRpcs, layerWebSocket(socket));
      return { client: { ...opened.client, ...desktopOnly }, close: opened.close };
    },
    requestPort: () => {},
  });
  const started = startHosted((socket) => void remote.receivePort(socket));
  return {
    client: () => started.then(remote.client),
    onReconnect: remote.onReconnect,
  };
}

let web: ReturnType<typeof createWebLibrary> | undefined;
const webLibrary = () =>
  servedByHost
    ? (web ??= createWebLibrary())
    : hosted
      ? (web ??= createHostedLibrary())
      : undefined;

let preview: Promise<LibraryClient> | undefined;

/** The client for the library process, or for the in-memory demo library in the web preview. */
export function libraryClient(): Promise<LibraryClient> {
  if (library) return library.client();
  const served = webLibrary();
  if (served) return served.client();
  // The web preview serves the demo seed from memory, only in development and in the
  // preview and site builds, so the desktop bundle never carries the seed's images.
  if (!import.meta.env.DEV && import.meta.env.MODE !== "preview" && import.meta.env.MODE !== "site")
    return Promise.reject(new Error("The library is only available in the desktop app."));
  preview ??= import("./preview/client.ts").then(({ createPreviewClient }) =>
    createPreviewClient(),
  );
  return preview;
}

/** Runs after a library restart, once `libraryClient()` already answers the new client. */
export function onReconnect(listener: Listener) {
  return (library ?? webLibrary())?.onReconnect(listener) ?? (() => {});
}
