import { FRAME_ORIGINS } from "./frame-origins.ts";
import { hasUnsafeUrlInput, normalizeHttpUrl, normalizeText } from "./url.ts";
import type { SafeEmbedCandidate, SafeEmbedKind, SafeEmbedProvider } from "./types.ts";

const PROVIDER_HOSTS = new Map<string, SafeEmbedProvider>([
  ["youtube.com", "youtube"],
  ["www.youtube.com", "youtube"],
  ["youtube-nocookie.com", "youtube"],
  ["www.youtube-nocookie.com", "youtube"],
  ["youtu.be", "youtube"],
  ["vimeo.com", "vimeo"],
  ["www.vimeo.com", "vimeo"],
  ["player.vimeo.com", "vimeo"],
  ["loom.com", "loom"],
  ["www.loom.com", "loom"],
  ["open.spotify.com", "spotify"],
  ["soundcloud.com", "soundcloud"],
  ["w.soundcloud.com", "soundcloud"],
  ["player.twitch.tv", "twitch"],
]);

const SPOTIFY_TYPES = new Set([
  "album",
  "artist",
  "audiobook",
  "episode",
  "playlist",
  "show",
  "track",
]);

const YOUTUBE_PATH_PREFIXES = new Set(["shorts", "embed", "live", "v"]);
const LOOM_PATH_PREFIXES = new Set(["share", "embed"]);
const SOUNDCLOUD_TRACK_HOSTS = new Set(["api.soundcloud.com", "soundcloud.com"]);
const META_EMBED_KEYS = new Set(["og:video", "og:video:url", "twitter:player"]);

const YOUTUBE_ID_RE = /^[a-zA-Z0-9_-]{6,32}$/u;
const VIMEO_ID_RE = /^\d{1,20}$/u;
const LOOM_ID_RE = /^[a-zA-Z0-9_-]{6,64}$/u;
const SPOTIFY_ID_RE = /^[a-zA-Z0-9]+$/u;
const TWITCH_ID_RE = /^[a-zA-Z0-9_-]{1,64}$/u;
const MEDIA_EXTENSION = /\.(?:m3u8|mp3|mp4|ogg|oga|ogv|webm)(?:$|[?#])/i;

function nonEmptyPathParts(pathname: string): string[] {
  const parts: string[] = [];
  let start = 0;
  for (let i = 0; i <= pathname.length; i++) {
    if (i === pathname.length || pathname.charCodeAt(i) === 0x2f) {
      if (i > start) parts.push(pathname.slice(start, i));
      start = i + 1;
    }
  }
  return parts;
}

function youtubeId(url: URL) {
  if (url.pathname === "/watch") return url.searchParams.get("v");
  const pathParts = nonEmptyPathParts(url.pathname);
  if (url.hostname === "youtu.be") return pathParts.length === 1 ? pathParts[0] : null;
  return pathParts.length === 2 && pathParts[0] && YOUTUBE_PATH_PREFIXES.has(pathParts[0])
    ? (pathParts[1] ?? null)
    : null;
}

function providerEmbedUrl(url: URL, provider: SafeEmbedProvider): string | null {
  if (provider === "youtube") {
    const id = youtubeId(url);
    return id && YOUTUBE_ID_RE.test(id)
      ? `${FRAME_ORIGINS.youtube}/embed/${encodeURIComponent(id)}`
      : null;
  }

  if (provider === "soundcloud") {
    if (url.hostname !== "w.soundcloud.com" || url.pathname !== "/player/") return null;
    const trackUrl = normalizeHttpUrl(url.searchParams.get("url"));
    if (!trackUrl) return null;
    const trackHost = new URL(trackUrl).hostname.toLowerCase();
    if (!SOUNDCLOUD_TRACK_HOSTS.has(trackHost)) return null;
    return `${FRAME_ORIGINS.soundcloud}/player/${url.search}`;
  }

  if (provider === "twitch") {
    if (url.pathname !== "/") return null;
    const channel = url.searchParams.get("channel");
    const video = url.searchParams.get("video");
    const validChannel = channel !== null && TWITCH_ID_RE.test(channel);
    const validVideo = video !== null && TWITCH_ID_RE.test(video);
    if (!validChannel && !validVideo) return null;
    const params = new URLSearchParams();
    if (validChannel && channel) params.set("channel", channel);
    if (validVideo && video) params.set("video", video);
    return `${FRAME_ORIGINS.twitch}/?${params.toString()}`;
  }

  const pathParts = nonEmptyPathParts(url.pathname);

  if (provider === "vimeo") {
    const id = pathParts[pathParts.length - 1];
    return id && VIMEO_ID_RE.test(id)
      ? `${FRAME_ORIGINS.vimeo}/video/${encodeURIComponent(id)}`
      : null;
  }

  if (provider === "loom") {
    const id = pathParts[pathParts.length - 1];
    return pathParts.length === 2 &&
      LOOM_PATH_PREFIXES.has(pathParts[0] ?? "") &&
      id &&
      LOOM_ID_RE.test(id)
      ? `${FRAME_ORIGINS.loom}/embed/${encodeURIComponent(id)}`
      : null;
  }

  if (provider === "spotify") {
    const [type, id] = pathParts;
    return type &&
      id &&
      pathParts.length === 2 &&
      SPOTIFY_TYPES.has(type) &&
      SPOTIFY_ID_RE.test(id)
      ? `${FRAME_ORIGINS.spotify}/embed/${encodeURIComponent(type)}/${encodeURIComponent(id)}`
      : null;
  }

  return null;
}

/**
 * The embed allowlist. An iframe passes only as a recognised player URL on a
 * provider host; direct audio and video pass only as a media file from a host
 * that is not a provider.
 */
/** Returns true only for exact allowlisted iframe embed provider hostnames. */
export function isTrustedEmbedHost(hostname: string): boolean {
  return PROVIDER_HOSTS.has(hostname.trim().toLowerCase());
}

export function embedCandidate(
  rawUrl: string | null,
  kind: SafeEmbedKind,
  pageUrl: string,
): Omit<SafeEmbedCandidate, "title"> | null {
  if (!rawUrl || hasUnsafeUrlInput(rawUrl)) return null;
  const sourceUrl = normalizeHttpUrl(rawUrl, pageUrl);
  if (!sourceUrl) return null;

  const url = new URL(sourceUrl);
  const provider = PROVIDER_HOSTS.get(url.hostname.toLowerCase());
  if (kind === "iframe") {
    if (!provider || url.port !== "") return null;
    const embedUrl = providerEmbedUrl(url, provider);
    return embedUrl ? { kind, provider, sourceUrl, embedUrl } : null;
  }

  if (provider || !MEDIA_EXTENSION.test(sourceUrl)) return null;
  return { kind, provider: "direct", sourceUrl, embedUrl: sourceUrl };
}

const URL_ATTRIBUTES = ["href", "xlink:href", "src", "poster", "cite"];

/**
 * Keeps an element's links to http(s) URLs resolved against the page, and holds
 * iframes and media sources to the embed allowlist. Capture and render share it
 * so stored and displayed HTML agree.
 */
export function applyEmbedPolicy(element: Element, pageUrl: string): void {
  for (const name of URL_ATTRIBUTES) {
    const raw = element.getAttribute(name);
    if (!raw) continue;
    const url = normalizeHttpUrl(raw, pageUrl);
    if (url) element.setAttribute(name, url);
    else element.removeAttribute(name);
  }

  const tagName = element.tagName.toLowerCase();
  if (tagName === "iframe") {
    const candidate = embedCandidate(element.getAttribute("src"), "iframe", pageUrl);
    if (!candidate) {
      element.remove();
      return;
    }
    element.setAttribute("src", candidate.embedUrl);
    element.setAttribute("loading", "lazy");
    element.setAttribute("referrerpolicy", "no-referrer");
    element.removeAttribute("allow");
    element.removeAttribute("allowfullscreen");
    return;
  }

  const mediaParent = element.parentElement?.tagName.toLowerCase();
  const inMedia = mediaParent === "video" || mediaParent === "audio";
  if (tagName !== "video" && tagName !== "audio" && !(tagName === "source" && inMedia)) return;
  const src = element.getAttribute("src");
  const kind = tagName === "audio" || mediaParent === "audio" ? "audio" : "video";
  if (src && !embedCandidate(src, kind, pageUrl)) {
    if (tagName === "source") element.remove();
    else element.removeAttribute("src");
  }
}

function titleFor(element: Element): string | undefined {
  return (
    normalizeText(element.getAttribute("title") ?? element.getAttribute("aria-label")) || undefined
  );
}

export function collectSafeEmbeds(document: Document, pageUrl: string): SafeEmbedCandidate[] {
  const candidates: SafeEmbedCandidate[] = [];
  const seen = new Set<string>();
  const add = (rawUrl: string | null, kind: SafeEmbedKind, title?: string) => {
    const candidate = embedCandidate(rawUrl, kind, pageUrl);
    if (!candidate) return;
    const key = `${candidate.kind}:${candidate.embedUrl}`;
    if (seen.has(key)) return;
    seen.add(key);
    candidates.push({ ...candidate, title });
  };

  for (const element of document.querySelectorAll("iframe[src], video[src], audio[src]")) {
    const tagName = element.tagName.toLowerCase();
    const kind = tagName === "iframe" ? "iframe" : tagName === "audio" ? "audio" : "video";
    add(element.getAttribute("src"), kind, titleFor(element));
  }

  for (const element of document.querySelectorAll(
    "video[poster], video source[src], audio source[src]",
  )) {
    const tagName = element.tagName.toLowerCase();
    const parentName = element.parentElement?.tagName.toLowerCase();
    const kind = tagName === "audio" || parentName === "audio" ? "audio" : "video";
    add(element.getAttribute("src"), kind, titleFor(element));
  }

  for (const element of document.querySelectorAll("meta[property], meta[name]")) {
    const key = (
      element.getAttribute("property") ??
      element.getAttribute("name") ??
      ""
    ).toLowerCase();
    if (META_EMBED_KEYS.has(key)) {
      add(element.getAttribute("content"), "iframe");
    }
  }

  return candidates;
}
