import { downloadImage, runHttp } from "./http.ts";
import type { LookupHost } from "./public-host.ts";
import { imageExtension } from "./x-post-media.ts";

const COVER_TIMEOUT_MS = 20_000;
const MAX_COVER_BYTES = 15 * 1024 * 1024;

/** A book cover's bytes, or null when the URL answers with anything but a picture. */
export async function downloadBookCover(
  url: string,
  options: { fetch?: typeof globalThis.fetch; lookupHost?: LookupHost } = {},
) {
  const bytes = await runHttp(
    downloadImage(url, {
      timeoutMs: COVER_TIMEOUT_MS,
      maxBytes: MAX_COVER_BYTES,
      lookupHost: options.lookupHost,
    }),
    options.fetch,
  );
  return bytes && imageExtension(bytes) ? bytes : null;
}
