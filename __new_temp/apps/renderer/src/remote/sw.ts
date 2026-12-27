import type { AssetHead } from "./assetChannel.ts";

/**
 * The hosted app's service worker. Library assets live on the user's computer, so a
 * request for `/library-assets/…` is answered by the page that asked, which fetches
 * it over its connection to that computer. Nothing else passes through here.
 */

/** What the page sends back on the request's port. */
export type AssetReply =
  | { head: AssetHead }
  | { chunk: ArrayBuffer }
  | { end: true }
  | { error: true };
export type AssetAsk = { type: "inkling-asset"; path: string; range: string | null };

type FetchEvent = Event & {
  request: Request;
  clientId: string;
  respondWith(response: Promise<Response>): void;
};
type ExtendableEvent = Event & { waitUntil(promise: Promise<unknown>): void };
type WindowClient = { postMessage(message: AssetAsk, transfer: Transferable[]): void };
type Worker = {
  location: Location;
  skipWaiting(): Promise<void>;
  clients: {
    claim(): Promise<void>;
    get(id: string): Promise<WindowClient | undefined>;
    matchAll(options: { type: "window" }): Promise<WindowClient[]>;
  };
  addEventListener(type: "install" | "activate", listener: (event: ExtendableEvent) => void): void;
  addEventListener(type: "fetch", listener: (event: FetchEvent) => void): void;
  addEventListener(
    type: "message",
    listener: (event: ExtendableEvent & { data: unknown }) => void,
  ): void;
};
const worker = self as unknown as Worker;
const prefix = "/library-assets/";

worker.addEventListener("install", (event) => event.waitUntil(worker.skipWaiting()));
worker.addEventListener("activate", (event) => event.waitUntil(worker.clients.claim()));
worker.addEventListener("message", (event) => {
  if (event.data === "claim") event.waitUntil(worker.clients.claim());
});

worker.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (url.origin !== worker.location.origin || !url.pathname.startsWith(prefix)) return;
  event.respondWith(fromPage(event, url.pathname.slice(prefix.length)));
});

async function fromPage(event: FetchEvent, path: string) {
  const client =
    (await worker.clients.get(event.clientId)) ??
    (await worker.clients.matchAll({ type: "window" }))[0];
  if (!client) return new Response(null, { status: 503 });
  const { port1, port2 } = new MessageChannel();
  client.postMessage({ type: "inkling-asset", path, range: event.request.headers.get("range") }, [
    port2,
  ]);
  return new Promise<Response>((resolve) => {
    let controller: ReadableStreamDefaultController<Uint8Array> | undefined;
    const body = new ReadableStream<Uint8Array>({
      start: (started) => {
        controller = started;
      },
      cancel: () => {
        port1.postMessage("cancel");
        port1.close();
      },
    });
    port1.addEventListener("message", ({ data }: MessageEvent<AssetReply>) => {
      if ("head" in data) {
        const { status, headers } = data.head;
        const empty = status === 204 || status === 304 || status >= 400;
        return resolve(new Response(empty ? null : body, { status, headers }));
      }
      if ("chunk" in data) return controller?.enqueue(new Uint8Array(data.chunk));
      port1.close();
      if ("end" in data) return controller?.close();
      resolve(new Response(null, { status: 502 }));
      controller?.error(new Error("The asset stopped arriving."));
    });
    port1.start();
  });
}
