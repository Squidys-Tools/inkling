import { type Channel, chunkBytes, createSender } from "./channel.ts";

/**
 * One library asset over its own data channel: the browser sends the request as JSON,
 * the computer answers with a JSON head, the body in binary pieces, and an empty
 * string to end it. Each request has its own channel, so a large video never holds
 * up the thumbnails behind it.
 */
export type AssetRequest = { path: string; range: string | null };
export type AssetHead = { status: number; headers: Record<string, string> };

export const assetChannelLabel = "asset";
const passedHeaders = ["content-type", "content-length", "content-range", "accept-ranges", "etag"];

/** A request the computer will serve: a path under the library's assets and a byte range. */
export function parseAssetRequest(text: string): AssetRequest | null {
  try {
    const { path, range } = JSON.parse(text) as Partial<AssetRequest>;
    if (typeof path !== "string" || path.length > 1024) return null;
    if (range !== null && range !== undefined && !/^bytes=\d*-\d*$/u.test(String(range)))
      return null;
    const url = new URL(`/library-assets/${path}`, "http://host");
    if (!url.pathname.startsWith("/library-assets/") || url.search || url.hash) return null;
    return { path: url.pathname.slice("/library-assets/".length), range: range ?? null };
  } catch {
    return null;
  }
}

/** The computer's side: answers one request from the library's web access. */
export async function serveAsset(channel: Channel, fetcher: typeof fetch = fetch) {
  channel.binaryType = "arraybuffer";
  const sender = createSender(channel);
  const text = await new Promise<unknown>((resolve) =>
    channel.addEventListener("message", ({ data }) => resolve(data)),
  );
  const request = typeof text === "string" ? parseAssetRequest(text) : null;
  if (!request) {
    sender.send(JSON.stringify({ status: 400, headers: {} } satisfies AssetHead));
    sender.send("");
    return;
  }
  let headSent = false;
  try {
    const response = await fetcher(`/library-assets/${request.path}`, {
      headers: request.range ? { range: request.range } : {},
    });
    const headers: Record<string, string> = {};
    for (const name of passedHeaders) {
      const value = response.headers.get(name);
      if (value !== null) headers[name] = value;
    }
    sender.send(JSON.stringify({ status: response.status, headers } satisfies AssetHead));
    headSent = true;
    const reader = response.body?.getReader();
    for (;;) {
      if (!reader) break;
      const { done, value } = await reader.read();
      if (done) break;
      for (let at = 0; at < value.byteLength; at += chunkBytes)
        sender.send(value.slice(at, at + chunkBytes).buffer);
      // Waits for the channel to drain, so a long video is read only as fast as it is sent.
      await sender.drained();
      if (channel.readyState !== "open") return void reader.cancel();
    }
  } catch {
    // After the head, only closing early tells the browser its body is cut short.
    if (headSent) return channel.close();
    sender.send(JSON.stringify({ status: 502, headers: {} } satisfies AssetHead));
  }
  sender.send("");
}

/** The browser's side: the asset as a streamed response, or a 502 if the channel fails. */
export function requestAsset(channel: Channel, request: AssetRequest) {
  channel.binaryType = "arraybuffer";
  return new Promise<{ head: AssetHead; body: ReadableStream<Uint8Array> }>((resolve, reject) => {
    let controller: ReadableStreamDefaultController<Uint8Array> | undefined;
    let ended = false;
    const body = new ReadableStream<Uint8Array>({
      start: (started) => {
        controller = started;
      },
      cancel: () => channel.close(),
    });
    channel.addEventListener("open", () => channel.send(JSON.stringify(request)));
    channel.addEventListener("message", ({ data }) => {
      if (data instanceof ArrayBuffer) return controller?.enqueue(new Uint8Array(data));
      if (data === "") {
        ended = true;
        controller?.close();
        return channel.close();
      }
      try {
        resolve({ head: JSON.parse(String(data)) as AssetHead, body });
      } catch {
        channel.close();
      }
    });
    channel.addEventListener("close", () => {
      if (ended) return;
      reject(new Error("The asset's channel closed early."));
      try {
        controller?.error(new Error("The asset's channel closed early."));
      } catch {
        // Already closed or errored.
      }
    });
  });
}
