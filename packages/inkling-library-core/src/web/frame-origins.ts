import { hasUnsafeUrlInput } from "./url.ts";

// Every origin an embed frame loads from. The app's CSP frame-src is built from
// this list, so a frame URL must match one of these exact origins or it renders empty.
export const FRAME_ORIGINS = {
  youtube: "https://www.youtube-nocookie.com",
  vimeo: "https://player.vimeo.com",
  loom: "https://www.loom.com",
  spotify: "https://open.spotify.com",
  soundcloud: "https://w.soundcloud.com",
  twitch: "https://player.twitch.tv",
  x: "https://platform.twitter.com",
} as const;

const ALLOWED_FRAME_ORIGINS = new Set<string>(Object.values(FRAME_ORIGINS));
const X_POST_ID_RE = /^\d{1,30}$/u;

/** Returns true only for an exact allowlisted HTTPS embed origin. */
export function isAllowedFrameOrigin(origin: string): boolean {
  return ALLOWED_FRAME_ORIGINS.has(origin);
}

/**
 * Validates that a candidate iframe URL resolves to an exact allowlisted HTTPS
 * origin with no embedded credentials or non-default port, preventing prefix-bypass bugs
 * such as `https://www.youtube-nocookie.com.evil.example/`.
 */
export function isAllowedFrameUrl(rawUrl: string): boolean {
  const trimmed = rawUrl.trim();
  if (!trimmed || hasUnsafeUrlInput(trimmed)) return false;
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return false;
  }
  return (
    parsed.protocol === "https:" &&
    parsed.username === "" &&
    parsed.password === "" &&
    parsed.port === "" &&
    ALLOWED_FRAME_ORIGINS.has(parsed.origin)
  );
}

export function xPostFrameUrl(postId: string, theme: "dark" | "light" = "dark") {
  const cleanedId = X_POST_ID_RE.test(postId.trim()) ? postId.trim() : "";
  const params = new URLSearchParams({ id: cleanedId, dnt: "true", theme });
  return `${FRAME_ORIGINS.x}/embed/Tweet.html?${params.toString()}`;
}
