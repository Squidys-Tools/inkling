import { parseRemoteLink } from "inkling-library-core/signal";
import { connectRemote, type RemoteSocket, type RemoteStatus } from "./browserPeer.ts";
import type { AssetAsk, AssetReply } from "./sw.ts";

/** True in the hosted web app at app.getinkling.dev, which reaches libraries over WebRTC. */
export const hosted = import.meta.env.MODE === "hosted";

type Pairing = { key: string; signalingUrl: string };
const storageKey = "inkling.remote";

function savedPairing(): Pairing | null {
  try {
    return parseRemoteLink(localStorage.getItem(storageKey) ?? "");
  } catch {
    return null;
  }
}

// main.tsx imports this first, so the key leaves the address bar before the router reads it.
function takePairing() {
  if (!hosted || typeof location === "undefined") return null;
  const linked = parseRemoteLink(location.hash);
  if (!linked) return savedPairing();
  history.replaceState(null, "", location.pathname);
  try {
    const hash = new URLSearchParams({ pair: linked.key, signal: linked.signalingUrl });
    localStorage.setItem(storageKey, `#${hash}`);
  } catch {
    // Without storage the library stays open until the page closes.
  }
  return linked;
}

const pairing = takePairing();

export type HostedStatus = RemoteStatus | "unpaired";
let status: HostedStatus = pairing ? "connecting" : "unpaired";
const listeners = new Set<() => void>();
export const hostedStatus = {
  get: () => status,
  subscribe(listener: () => void) {
    listeners.add(listener);
    return () => void listeners.delete(listener);
  },
};
const setStatus = (next: HostedStatus) => {
  status = next;
  for (const listener of listeners) listener();
};

/** Forgets this browser's library, as after a link from another computer is wanted. */
export function forgetLibrary() {
  try {
    localStorage.removeItem(storageKey);
  } catch {
    // Nothing saved.
  }
  location.reload();
}

const session = Promise.withResolvers<() => Promise<string | null>>();
/** The sign-in gate hands over Clerk's token getter once the user is signed in. */
export const provideSessionToken = (getToken: () => Promise<string | null>) =>
  session.resolve(getToken);

async function answerAssets(fetchAsset: ReturnType<typeof connectRemote>["fetchAsset"]) {
  navigator.serviceWorker.addEventListener("message", (event: MessageEvent<AssetAsk>) => {
    const [port] = event.ports;
    if (event.data?.type !== "inkling-asset" || !port) return;
    const reply = (message: AssetReply, transfer: Transferable[] = []) =>
      port.postMessage(message, transfer);
    const pending = fetchAsset({ path: event.data.path, range: event.data.range });
    if (!pending) {
      reply({ head: { status: 503, headers: {} } });
      return reply({ end: true });
    }
    void pending.then(
      async ({ head, body }) => {
        reply({ head });
        const reader = body.getReader();
        port.addEventListener("message", () => void reader.cancel());
        port.start();
        try {
          for (;;) {
            const { done, value } = await reader.read();
            if (done) return reply({ end: true });
            const chunk = value.slice().buffer;
            reply({ chunk }, [chunk]);
          }
        } catch {
          reply({ error: true });
        }
      },
      () => reply({ error: true }),
    );
  });
  const registration = await navigator.serviceWorker.register("/sw.js", {
    type: "module",
    scope: "/",
  });
  // Assets requested before the worker controls this page would miss it.
  if (navigator.serviceWorker.controller) return;
  const controlled = new Promise((resolve) =>
    navigator.serviceWorker.addEventListener("controllerchange", resolve, { once: true }),
  );
  // After a hard reload the worker is already active and never claims this page by itself.
  registration.active?.postMessage("claim");
  await controlled;
}

/** Connects to the paired library and hands every trusted connection's socket to `onSocket`. */
export async function startHosted(onSocket: (socket: RemoteSocket) => void) {
  if (!pairing)
    throw new Error("Open the link from inkling on your computer to use your library here.");
  const remote = connectRemote({
    key: pairing.key,
    signalingUrl: pairing.signalingUrl,
    sessionToken: async () => (await session.promise)(),
    onSocket,
    onStatus: setStatus,
  });
  await answerAssets(remote.fetchAsset);
}
