import { Predicate } from "effect";
import { downloadImage, runHttp } from "./http.ts";
import type { LookupHost } from "./public-host.ts";
import { normalizeHttpUrl, uniqueStrings } from "./url.ts";
import { imageExtension } from "./x-post-media.ts";

export const MAX_ARTICLE_IMAGES = 24;
export const MAX_ARTICLE_IMAGE_BYTES = 5 * 1024 * 1024;
export const MAX_ARTICLE_IMAGES_TOTAL_BYTES = 40 * 1024 * 1024;
const ARTICLE_IMAGE_TIMEOUT_MS = 15_000;

/** Where a saved article's pictures have library copies: source URL to `assets/items/<id>/…`. */
export function localArticleImages(metadata: Record<string, unknown>) {
  const value = metadata.localImages;
  const local = new Map<string, string>();
  if (!Predicate.isObject(value)) return local;
  for (const [url, path] of Object.entries(value))
    if (Predicate.isString(path)) local.set(url, path);
  return local;
}

/** The picture a card draws for a saved page, as the renderer's card model picks it. */
export const articleLeadImage = (metadata: Record<string, unknown>) =>
  Array.isArray(metadata.imageUrls)
    ? metadata.imageUrls
        .map((url) => (Predicate.isString(url) ? normalizeHttpUrl(url) : null))
        .find((url) => url !== null)
    : undefined;

/**
 * The pictures a saved page shows, lead image first, with no library copy yet. Keys are
 * normalized the way the reader's embed policy normalizes an `<img src>`, so its lookup matches.
 */
export async function missingArticleImages(metadata: Record<string, unknown>) {
  const pageUrl = Predicate.isString(metadata.sourceUrl) ? metadata.sourceUrl : undefined;
  const lead = articleLeadImage(metadata);
  const inline: string[] = [];
  if (Predicate.isString(metadata.html) && metadata.html.trim()) {
    // Imported on use: a static import puts linkedom on the library process's startup path.
    const { parseHTML } = await import("linkedom");
    const { document } = parseHTML(`<html><head></head><body>${metadata.html}</body></html>`);
    for (const image of document.querySelectorAll("img[src]")) {
      const url = normalizeHttpUrl(image.getAttribute("src"), pageUrl);
      if (url) inline.push(url);
    }
  }
  const local = localArticleImages(metadata);
  return uniqueStrings([...(lead ? [lead] : []), ...inline])
    .slice(0, MAX_ARTICLE_IMAGES)
    .filter((url) => !local.has(url));
}

/** A picture from a saved page, or null when it answers with anything but a known image. */
export async function downloadArticleImage(
  url: string,
  options: { fetch?: typeof globalThis.fetch; lookupHost?: LookupHost } = {},
) {
  const bytes = await runHttp(
    downloadImage(url, {
      timeoutMs: ARTICLE_IMAGE_TIMEOUT_MS,
      maxBytes: MAX_ARTICLE_IMAGE_BYTES,
      lookupHost: options.lookupHost,
    }),
    options.fetch,
  );
  return bytes && imageExtension(bytes) ? bytes : null;
}
