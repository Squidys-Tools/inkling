import { hasUnsafeUrlInput, isWebUrl } from "inkling-library-core/web/url";
import { desktop } from "../desktop.ts";
import { hosted } from "../remote/hosted.ts";
import { servedByHost } from "./webHost.ts";

// The hosted app's service worker answers this path from the user's computer.
const libraryAssets =
  desktop !== undefined
    ? "app://local/library-assets/"
    : servedByHost || hosted
      ? "/library-assets/"
      : undefined;

/**
 * The URL the window loads a library asset from. Paths are relative to the
 * library folder (`assets/items/<id>/...`); anything else, or any segment that
 * could step outside it, gets no URL rather than a guessed one. The preview's
 * demo items carry their own URLs instead.
 */
export function assetUrl(path: string | null | undefined, base = libraryAssets) {
  if (!path) return undefined;
  if (!base) return /^(?:blob:|data:|https?:|\/)/u.test(path) ? path : undefined;
  const relative = path.replaceAll("\\", "/");
  if (!relative.startsWith("assets/")) return undefined;
  const segments = relative.slice("assets/".length).split("/");
  if (
    segments.some(
      (segment) => !segment || segment === "." || segment === ".." || segment.includes(":"),
    )
  )
    return undefined;
  return `${base}${segments.map(encodeURIComponent).join("/")}`;
}

/** Sanitizes an external href target, rejecting unsafe schemes, credentials, and control characters. */
export function sanitizeExternalHref(value: string | null | undefined): string | undefined {
  if (!value) return undefined;
  const trimmed = value.trim();
  if (!trimmed || hasUnsafeUrlInput(trimmed) || !isWebUrl(trimmed)) return undefined;
  try {
    const url = new URL(trimmed);
    return url.protocol === "http:" || url.protocol === "https:" ? url.toString() : undefined;
  } catch {
    return undefined;
  }
}

export function webUrl(value: string | null | undefined) {
  return sanitizeExternalHref(value);
}

export function hostname(url: string | undefined) {
  if (!url) return undefined;
  try {
    return new URL(url).hostname.replace(/^www\./u, "");
  } catch {
    return undefined;
  }
}
