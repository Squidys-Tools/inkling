import { hasUnsafeUrlInput, isWebUrl } from "inkling-library-core/web/url";

/** Sanitizes an editor link target, allowing only credential-free `http:`/`https:` URLs. */
export function sanitizeLinkHref(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed || hasUnsafeUrlInput(trimmed) || !isWebUrl(trimmed)) return null;
  try {
    const parsed = new URL(trimmed);
    return parsed.protocol === "http:" || parsed.protocol === "https:" ? parsed.toString() : null;
  } catch {
    return null;
  }
}
