import createDOMPurify, { type WindowLike } from "dompurify";
import { applyEmbedPolicy } from "inkling-library-core/web/embeds";
import { isAllowedFrameUrl } from "inkling-library-core/web/frame-origins";
import { normalizeHttpUrl } from "inkling-library-core/web/url";

// Tags the reader draws, each with its own style in ArticleContent.
const STYLED = [
  "p",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "ul",
  "ol",
  "li",
  "blockquote",
  "pre",
  "code",
  "a",
  "figure",
  "figcaption",
  "hr",
  "table",
  "caption",
  "thead",
  "tbody",
  "tfoot",
  "tr",
  "th",
  "td",
  "img",
  "video",
  "audio",
  "source",
  "iframe",
  "dl",
  "dt",
  "dd",
] as const;

// Tags kept for their meaning or their block structure, drawn with the browser's defaults.
const PLAIN = [
  "div",
  "section",
  "article",
  "header",
  "footer",
  "main",
  "aside",
  "address",
  "details",
  "summary",
  "span",
  "em",
  "i",
  "strong",
  "b",
  "u",
  "s",
  "del",
  "ins",
  "mark",
  "small",
  "sub",
  "sup",
  "abbr",
  "cite",
  "q",
  "kbd",
  "samp",
  "var",
  "dfn",
  "time",
  "br",
  "wbr",
] as const;

// Dropped with everything inside them: nothing in them reads as article text.
const DROPPED = new Set([
  "script",
  "style",
  "template",
  "noscript",
  "svg",
  "math",
  "form",
  "button",
  "input",
  "select",
  "textarea",
  "option",
  "canvas",
  "object",
  "embed",
  "head",
  "title",
  "meta",
  "link",
]);

export type ArticleTag = (typeof STYLED)[number] | (typeof PLAIN)[number];
const KEPT = new Set<string>([...STYLED, ...PLAIN]);
const isArticleTag = (name: string): name is ArticleTag => KEPT.has(name);

// Whitespace between rows or items is not content, and React refuses it inside a table.
const NO_TEXT = new Set(["table", "thead", "tbody", "tfoot", "tr", "ul", "ol", "dl"]);
const VOID_TAGS = new Set<ArticleTag>(["img", "hr", "br", "wbr", "iframe"]);

const SANITIZE_CONFIG = {
  ADD_TAGS: ["iframe"],
  FORBID_TAGS: [
    "script",
    "style",
    "form",
    "input",
    "button",
    "select",
    "textarea",
    "object",
    "embed",
    "applet",
    "base",
    "meta",
    "link",
    "template",
    "noscript",
    "svg",
    "math",
  ],
  ADD_FORBID_CONTENTS: ["form", "template", "noscript", "svg", "math"],
  FORBID_ATTR: [
    "style",
    "srcset",
    "srcdoc",
    "formaction",
    "xlink:href",
    "action",
    "background",
    "ping",
    "popover",
    "popovertarget",
    "popovertargetaction",
  ],
  ALLOW_DATA_ATTR: false,
  RETURN_DOM_FRAGMENT: true as const,
};

/** Every attribute that can reach the page, by its React name. */
type ArticleProps = {
  title?: string;
  dir?: "ltr" | "rtl" | "auto";
  href?: string;
  rel?: "noopener noreferrer";
  src?: string;
  alt?: string;
  width?: number;
  height?: number;
  loading?: "lazy";
  decoding?: "async";
  referrerPolicy?: "strict-origin-when-cross-origin";
  poster?: string;
  controls?: boolean;
  preload?: "none";
  type?: string;
  start?: number;
  reversed?: boolean;
  value?: number;
  colSpan?: number;
  rowSpan?: number;
  dateTime?: string;
};
export type ArticleElement = {
  tag: ArticleTag;
  props: ArticleProps;
  children: ArticleNode[];
  /** The opening paragraph the capture marked with `article-lede`. */
  lede: boolean;
};
export type ArticleNode = string | ArticleElement;

const integer = (value: string | null) => {
  const parsed = value === null ? Number.NaN : Number.parseInt(value, 10);
  return Number.isFinite(parsed) && parsed >= 0 && parsed < 100_000 ? parsed : undefined;
};

const getAttr = (element: Element, name: string) => element.getAttribute(name) || undefined;
const getIntAttr = (element: Element, name: string) => integer(element.getAttribute(name));

const isFrameUrl = (url: string) => isAllowedFrameUrl(url);

// Only these attributes reach React, each checked for its tag. URLs have already
// been through the embed policy, which keeps http(s) links and allowlisted players.
function propsFor(element: Element, tag: ArticleTag, parent: string): ArticleProps | null {
  const props: ArticleProps = {};
  const direction = getAttr(element, "dir");
  if (direction === "ltr" || direction === "rtl" || direction === "auto") props.dir = direction;
  props.title = getAttr(element, "title");
  switch (tag) {
    case "a": {
      const safeHref = normalizeHttpUrl(getAttr(element, "href"));
      if (safeHref) {
        props.href = safeHref;
        props.rel = "noopener noreferrer";
      }
      break;
    }
    case "img":
      props.src = getAttr(element, "src");
      props.alt = getAttr(element, "alt");
      props.width = getIntAttr(element, "width");
      props.height = getIntAttr(element, "height");
      if (!props.src) return null;
      props.loading = "lazy";
      props.decoding = "async";
      break;
    case "iframe": {
      const src = getAttr(element, "src");
      if (!src || !isFrameUrl(src)) return null;
      props.src = src;
      props.loading = "lazy";
      // YouTube refuses a player it cannot identify by Referer (its error 153);
      // an app:// page has none to send, so the desktop's frame-referer hook
      // supplies one and this only covers pages on a real http(s) origin.
      props.referrerPolicy = "strict-origin-when-cross-origin";
      break;
    }
    case "video":
      props.poster = getAttr(element, "poster");
      props.src = getAttr(element, "src");
      props.controls = true;
      // Remote media loads nothing until the user plays it.
      props.preload = "none";
      break;
    case "audio":
      props.src = getAttr(element, "src");
      props.controls = true;
      props.preload = "none";
      break;
    case "source":
      if (parent !== "video" && parent !== "audio") return null;
      props.src = getAttr(element, "src");
      props.type = getAttr(element, "type");
      if (!props.src) return null;
      break;
    case "ol":
      props.start = getIntAttr(element, "start");
      if (element.hasAttribute("reversed")) props.reversed = true;
      break;
    case "li":
      props.value = getIntAttr(element, "value");
      break;
    case "td":
    case "th":
      props.colSpan = getIntAttr(element, "colspan");
      props.rowSpan = getIntAttr(element, "rowspan");
      break;
    case "time":
      props.dateTime = getAttr(element, "datetime");
      break;
  }
  return props;
}

const isElement = (node: Node): node is Element => node.nodeType === 1;

function appendChildren(parent: ParentNode, parentTag: string, out: ArticleNode[]): void {
  const skipWhitespace = NO_TEXT.has(parentTag);
  for (const child of parent.childNodes) {
    if (child.nodeType === 3) {
      const value = child.textContent ?? "";
      if (value && !(skipWhitespace && !value.trim())) out.push(value);
      continue;
    }
    if (!isElement(child)) continue;
    const name = child.localName;
    if (DROPPED.has(name)) continue;
    if (!isArticleTag(name)) {
      // An unknown wrapper (a <picture>, a custom element) gives way to its content.
      appendChildren(child, parentTag, out);
      continue;
    }
    const props = propsFor(child, name, parentTag);
    if (!props) continue;
    const children: ArticleNode[] = [];
    if (!VOID_TAGS.has(name)) appendChildren(child, name, children);
    if (name === "video" || name === "audio") {
      let playable = Boolean(props.src);
      if (!playable) {
        for (let i = 0; i < children.length; i++) {
          const node = children[i]!;
          if (typeof node !== "string" && node.tag === "source") {
            playable = true;
            break;
          }
        }
      }
      if (!playable) continue;
    }
    out.push({
      tag: name,
      props,
      children,
      lede: name === "p" && child.classList.contains("article-lede"),
    });
  }
}

type SanitizeContext = {
  pageUrl: string;
  localImage: (url: string) => string | undefined;
};

type CachedPurifier = {
  purify: ReturnType<typeof createDOMPurify>;
  context: SanitizeContext | null;
};

const purifierCache = new WeakMap<object, CachedPurifier>();

function getPurifier(window: WindowLike): CachedPurifier {
  const key = window as object;
  const cached = purifierCache.get(key);
  if (cached) return cached;

  const purify = createDOMPurify(window);
  if (!purify.isSupported) throw new Error("articleTree needs a spec-compliant DOM");
  const entry: CachedPurifier = { purify, context: null };
  purify.addHook("afterSanitizeAttributes", (node) => {
    const ctx = entry.context;
    if (!ctx) return;
    applyEmbedPolicy(node, ctx.pageUrl);
    const src = node.localName === "img" ? node.getAttribute("src") : null;
    const local = src ? ctx.localImage(src) : undefined;
    if (local) node.setAttribute("src", local);
  });
  purifierCache.set(key, entry);
  return entry;
}

const defaultLocalImage = () => undefined;

/**
 * The trust boundary for stored article HTML, which also comes from imports and older
 * versions. DOMPurify needs a spec-compliant DOM (on linkedom it returns its input
 * unchanged). `localImage` may swap in the library's copy of an `<img>` only after
 * the embed policy has checked its URL.
 */
export function articleTree(
  window: WindowLike,
  html: string,
  pageUrl: string,
  localImage: (url: string) => string | undefined = defaultLocalImage,
): ArticleNode[] {
  const entry = getPurifier(window);
  const previous = entry.context;
  entry.context = { pageUrl, localImage };
  let fragment: DocumentFragment | null;
  try {
    fragment = entry.purify.sanitize(html, SANITIZE_CONFIG);
  } finally {
    entry.context = previous;
  }
  if (!fragment) return [];
  const out: ArticleNode[] = [];
  appendChildren(fragment, "article", out);
  return out;
}
