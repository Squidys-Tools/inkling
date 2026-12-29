import type { LibraryCard } from "inkling-library-core/models";
import {
  hasUnsafeUrlInput,
  isWebUrl,
  safePublicImageUrl as coreSafePublicImageUrl,
} from "inkling-library-core/web/url";
import {
  buildImageCapturePayload,
  buildQuoteCapturePayload,
  buildUrlCapturePayload,
} from "./capture";
import type { ExtensionCapturePayload as CapturePayloadV1 } from "./transport.ts";

const VIDEO_LINK_RE = /(?:youtube\.com\/watch|youtu\.be\/|vimeo\.com\/\d+|twitch\.tv\/videos\/)/iu;
const WHITESPACE_RE = /\s+/gu;
const X_POST_HOSTS = new Set(["x.com", "twitter.com", "mobile.twitter.com"]);

// X titles a post's page `Name on X: "text" / X`, after an unread count like `(3) `, in
// English only; the app fetches the real post after saving.
const xPostTitle = /^(?:\(\d+\) )?(.+?) on X: "([\s\S]+)" \/ X$/u;
const xPostPath = /^\/([^/]+)\/status\/(\d{1,30})(?:\/|$)/u;

const videoLinkFromSourceUrl = (url: string) => VIDEO_LINK_RE.test(url);
const safePublicImageUrl = (raw: string | undefined) => coreSafePublicImageUrl(raw);

function stripWwwPrefix(hostname: string): string {
  return hostname.startsWith("www.") ? hostname.slice(4) : hostname;
}

function lastPathSegment(pathname: string): string {
  let end = pathname.length;
  while (end > 0 && pathname.charCodeAt(end - 1) === 47) end -= 1;
  if (end === 0) return "image";
  const slash = pathname.lastIndexOf("/", end - 1);
  return pathname.slice(slash + 1, end) || "image";
}

const NON_WEB_TAB_PREFIXES = [
  "chrome:",
  "chrome-extension:",
  "moz-extension:",
  "safari-extension:",
  "safari-web-extension:",
  "edge:",
  "brave:",
  "about:",
  "view-source:",
  "devtools:",
  "file:",
  "blob:",
  "data:",
  "javascript:",
  "vbscript:",
];

function parseWebTabUrl(rawUrl: string | undefined): URL | null {
  const trimmed = rawUrl?.trim() ?? "";
  if (!trimmed || hasUnsafeUrlInput(trimmed)) return null;
  const lower = trimmed.toLowerCase();
  if (NON_WEB_TAB_PREFIXES.some((prefix) => lower.startsWith(prefix))) return null;
  if (!isWebUrl(trimmed)) return null;
  try {
    const parsed = new URL(buildUrlCapturePayload(trimmed, "").url);
    if (
      (parsed.protocol !== "http:" && parsed.protocol !== "https:") ||
      parsed.username ||
      parsed.password ||
      !parsed.hostname
    ) {
      return null;
    }
    return parsed;
  } catch {
    return null;
  }
}

function resolvePageTitle(rawPageTitle: string, hostname: string): string {
  return rawPageTitle || hostname;
}

/**
 * Runs inside the page through `scripting.executeScript`, so it must stand
 * alone: no imports, no closure. It reads what the page says about itself and
 * the current selection, nothing else.
 */
export function readPage() {
  const meta = (...names: string[]) => {
    for (const name of names) {
      const content = document
        .querySelector(`meta[property="${name}"], meta[name="${name}"]`)
        ?.getAttribute("content")
        ?.trim();
      if (content) return content;
    }
    return "";
  };
  const shownImage = document.contentType.startsWith("image/") ? document.images[0] : undefined;
  let image = "";
  try {
    const declared = meta("og:image", "og:image:url", "twitter:image", "twitter:image:src");
    image = declared ? new URL(declared, document.baseURI).href : "";
  } catch {
    image = "";
  }
  return {
    contentType: document.contentType,
    selection: window.getSelection()?.toString() ?? "",
    description: meta("og:description", "twitter:description", "description"),
    image,
    width: shownImage?.naturalWidth ?? 0,
    height: shownImage?.naturalHeight ?? 0,
  };
}

export type PageFacts = ReturnType<typeof readPage>;

/** One way to save the page: what goes to the app, and the card it will make. */
export type Choice = {
  id: "page" | "quote" | "image";
  /** What the card is, in the words of the popup's heading. */
  noun: string;
  /** The text field the user may change before saving, if this kind has one. */
  field?: { label: string; value: string };
  build: (field: string) => { payload: CapturePayloadV1; card: LibraryCard };
};

const text = (value: unknown, max: number) =>
  typeof value === "string" && value.length > 0
    ? value.replace(WHITESPACE_RE, " ").trim().slice(0, max)
    : "";

const card = (fields: Partial<LibraryCard> & Pick<LibraryCard, "kind" | "title">): LibraryCard => {
  const now = Date.now();
  return {
    id: "preview",
    description: null,
    sourceUrl: null,
    sourceLabel: null,
    localAssetPath: null,
    thumbnailPath: null,
    ocrText: "",
    createdAt: now,
    updatedAt: now,
    archived: false,
    hasArticleContent: false,
    metadata: {},
    ...fields,
  };
};

function xPost(url: URL, urlHref: string, title: string) {
  if (!X_POST_HOSTS.has(stripWwwPrefix(url.hostname))) return undefined;
  const path = xPostPath.exec(url.pathname);
  if (!path) return undefined;
  const words = xPostTitle.exec(title);
  if (!words) return undefined;
  return {
    provider: "x",
    postUrl: urlHref,
    postId: path[2],
    authorName: words[1],
    authorHandle: path[1] === "i" ? undefined : path[1],
    text: words[2],
  };
}

function pageNoun(url: URL, urlHref: string, contentType: string, social: unknown) {
  if (social) return "post";
  if (videoLinkFromSourceUrl(urlHref)) return "video";
  if (contentType === "application/pdf" || url.pathname.toLowerCase().endsWith(".pdf"))
    return "PDF";
  return "page";
}

/**
 * The ways to save the open tab, the first being the one the popup picks.
 * Returns an empty array when the tab is not a saveable HTTP(S) web page
 * (for example `chrome://`, `about:blank`, or `file://`). `facts` is null when
 * the page could not be read, as on the Chrome Web Store, and the popup falls
 * back to the tab alone.
 */
export function pageChoices(
  tab: { url?: string; title?: string },
  facts: Partial<PageFacts> | null,
): Choice[] {
  const url = parseWebTabUrl(tab.url);
  if (!url) return [];

  const urlHref = url.href;
  const rawPageTitle = text(tab.title, 500);
  const contentType = text(facts?.contentType, 100).toLowerCase();
  const hostname = url.hostname;
  const pageTitle = resolvePageTitle(rawPageTitle, hostname);

  if (contentType.startsWith("image/")) {
    const name = lastPathSegment(url.pathname);
    const width = Number(facts?.width) || 0;
    const height = Number(facts?.height) || 0;
    return [
      {
        id: "image",
        noun: "image",
        build: () => ({
          payload: buildImageCapturePayload(urlHref, urlHref, ""),
          card: card({
            kind: "image",
            // The app names a downloaded image after its last path segment.
            title: name.slice(0, 80),
            sourceUrl: urlHref,
            sourceLabel: hostname,
            metadata:
              width && height
                ? { imageUrls: [urlHref], mediaWidth: width, mediaHeight: height }
                : { imageUrls: [urlHref] },
          }),
        }),
      },
    ];
  }

  const social = xPost(url, urlHref, rawPageTitle);
  // The popup loads this itself, so a page must not point it at the user's own network.
  const image = safePublicImageUrl(facts?.image);
  const description = text(facts?.description, 300);
  const page: Choice = {
    id: "page",
    noun: pageNoun(url, urlHref, contentType, social),
    field: { label: "Title", value: pageTitle },
    build: (title) => {
      const payload = buildUrlCapturePayload(urlHref, title);
      return {
        payload,
        card: card({
          kind: "url",
          title: resolvePageTitle(payload.title, hostname),
          description: description || null,
          sourceUrl: payload.url,
          sourceLabel: hostname,
          metadata: { imageUrls: image ? [image] : [], ...(social && { social }) },
        }),
      };
    },
  };

  const selection = typeof facts?.selection === "string" ? facts.selection.trim() : "";
  if (!selection) return [page];
  const quote: Choice = {
    id: "quote",
    noun: "quote",
    field: { label: "Source", value: pageTitle },
    build: (attribution) => {
      const payload = buildQuoteCapturePayload(urlHref, selection, attribution);
      return {
        payload,
        card: card({
          kind: "quote",
          title: payload.selection,
          description: payload.attribution,
          sourceUrl: payload.url,
          sourceLabel: hostname,
        }),
      };
    },
  };
  return [quote, page];
}
