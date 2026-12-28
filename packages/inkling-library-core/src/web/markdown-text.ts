import { decodeHTMLStrict } from "entities";

// A void or block-level tag ends a line or separates blocks, so `foo<br>bar` must
// not come back as `foobar`. An inline wrapper such as `<em>` marks up one run and
// contributes nothing.
const BOUNDARY_HTML_TAGS = new Set([
  "br",
  "hr",
  "img",
  "input",
  "address",
  "article",
  "aside",
  "blockquote",
  "body",
  "caption",
  "dd",
  "details",
  "dialog",
  "div",
  "dl",
  "dt",
  "fieldset",
  "figcaption",
  "figure",
  "footer",
  "form",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "head",
  "header",
  "hgroup",
  "html",
  "li",
  "main",
  "nav",
  "ol",
  "p",
  "pre",
  "section",
  "table",
  "tbody",
  "td",
  "tfoot",
  "th",
  "thead",
  "tr",
  "ul",
]);

const HTML_TAG_NAME_RE = /^<+\/?([a-z][\w-]*)/iu;
const COMMENT_AT_RE = /<!--[\s\S]*?-->/yu;
const AUTOLINK_AT_RE = /<([a-zA-Z][a-zA-Z0-9+.-]{1,31}:[^<>\s]*)>/yu;
const EMAIL_AUTOLINK_AT_RE = /<([^<>\s@]+@[^<>\s@]+)>/yu;
const TAG_START_AT_RE = /<(?:\/?[a-zA-Z]|![a-zA-Z]|\?)/yu;

const WORD_CHAR_RE = /[\p{L}\p{N}_]/u;
const UNDERSCORE_3_RE = /(___)(.*?)\1/gu;
const UNDERSCORE_2_RE = /(__)(.*?)\1/gu;
const UNDERSCORE_1_RE = /(_)(.*?)\1/gu;

const FENCED_CODE_RE = /```[\s\S]*?```/gu;
const FENCE_EDGE_RE = /^```[^\n]*\n?|\n?```$/gu;
const UNCLOSED_FENCE_RE = /^\s*`{3,}[^\n]*$/gmu;
const INLINE_CODE_RE = /`([^`]+)`/gu;
const IMAGE_OR_LINK_RE = /!\[([^\]]*)\]\([^)]*\)|\[([^\]]+)\]\([^)]*\)/gu;
const STAR_3_RE = /(\*\*\*)(.*?)\1/gu;
const STAR_2_RE = /(\*\*)(.*?)\1/gu;
const STAR_1_RE = /(\*)(.*?)\1/gu;
const STRIKE_RE = /(~~)(.*?)\1/gu;
const HEADING_RE = /^\s{0,3}#{1,6}\s+/gmu;
const BLOCKQUOTE_RE = /^\s*>\s?/gmu;
const LIST_MARKER_RE = /^\s*(?:[-+*]|\d+[.)])\s+(?:\[[ xX]\]\s+)?/gmu;
const WHITESPACE_COLLAPSE_RE = /\s+/gu;
const SPACE_BEFORE_PUNCT_RE = / ([.,;!?])/gu;
const PLACEHOLDER_RE = /\x00(\d+)\x00/gu;

function htmlTagName(raw: string): string {
  const match = HTML_TAG_NAME_RE.exec(raw.trim());
  return match?.[1]?.toLocaleLowerCase() ?? "";
}

// A tag is a word boundary when the document put words on either side of it;
// every other tag is markup around one run and contributes nothing.
function htmlTagBoundary(raw: string): string {
  return BOUNDARY_HTML_TAGS.has(htmlTagName(raw)) ? " " : "";
}

// CommonMark recognises a raw tag for inline parsing, and anything else is
// literal text, so a `<` that does not open a tag survives with the words
// around it.
function stripHtmlTags(value: string): string {
  let opening = value.indexOf("<");
  if (opening === -1) return value;

  let result = "";
  let cursor = 0;
  while (opening !== -1) {
    COMMENT_AT_RE.lastIndex = opening;
    const comment = COMMENT_AT_RE.exec(value);
    if (comment) {
      result += value.slice(cursor, opening);
      cursor = opening + comment[0].length;
      opening = value.indexOf("<", cursor);
      continue;
    }
    // An autolink unwraps to its inner text, so the URL the user wrote survives.
    AUTOLINK_AT_RE.lastIndex = opening;
    const autolink = AUTOLINK_AT_RE.exec(value);
    if (autolink) {
      result += value.slice(cursor, opening) + autolink[1];
      cursor = opening + autolink[0].length;
      opening = value.indexOf("<", cursor);
      continue;
    }
    EMAIL_AUTOLINK_AT_RE.lastIndex = opening;
    const emailAutolink = EMAIL_AUTOLINK_AT_RE.exec(value);
    if (emailAutolink) {
      result += value.slice(cursor, opening) + emailAutolink[1];
      cursor = opening + emailAutolink[0].length;
      opening = value.indexOf("<", cursor);
      continue;
    }
    TAG_START_AT_RE.lastIndex = opening;
    if (!TAG_START_AT_RE.test(value)) {
      result += value.slice(cursor, opening + 1);
      cursor = opening + 1;
      opening = value.indexOf("<", cursor);
      continue;
    }
    const closing = value.indexOf(">", opening + 1);
    if (closing === -1) {
      result += value.slice(cursor);
      return result;
    }
    result += value.slice(cursor, opening) + htmlTagBoundary(value.slice(opening, closing + 1));
    cursor = closing + 1;
    opening = value.indexOf("<", cursor);
  }
  return result + value.slice(cursor);
}

// Intraword `_` is literal in CommonMark in any script (`é_foo_é` is one word),
// so the guard must recognize non-ASCII letters. Star emphasis has no guard.
function stripUnderscoreEmphasis(value: string, pattern: RegExp): string {
  return value.replace(
    pattern,
    (match, _marker: string, inner: string, offset: number, whole: string) => {
      const before = offset > 0 ? (whole[offset - 1] ?? "") : "";
      const after = offset + match.length < whole.length ? (whole[offset + match.length] ?? "") : "";
      return WORD_CHAR_RE.test(before) || WORD_CHAR_RE.test(after) ? match : inner;
    },
  );
}

// Storage saves this as a note's description and the renderer shows it before the
// save returns, so both processes import this one function.
export function markdownToPlainText(markdown: string): string {
  if (!markdown || !markdown.trim()) {
    return "";
  }
  const code: string[] = [];
  const protect = (value: string) => {
    const index = code.push(value) - 1;
    return `\u0000${index}\u0000`;
  };

  let source = markdown;
  if (source.includes("`")) {
    source = source
      .replace(FENCED_CODE_RE, (block) => {
        const inner = block.replace(FENCE_EDGE_RE, "").trim();
        return inner ? protect(inner) : "";
      })
      .replace(UNCLOSED_FENCE_RE, "")
      .replace(INLINE_CODE_RE, (_, value: string) => protect(value));
  }
  if (source.includes("[")) {
    source = source.replace(IMAGE_OR_LINK_RE, (_, img: string | undefined, link: string | undefined) =>
      img ?? link ?? "",
    );
  }
  if (source.includes("*")) {
    source = source
      .replace(STAR_3_RE, "$2")
      .replace(STAR_2_RE, "$2")
      .replace(STAR_1_RE, "$2");
  }
  if (source.includes("~~")) {
    source = source.replace(STRIKE_RE, "$2");
  }
  source = source
    .replace(HEADING_RE, "")
    .replace(BLOCKQUOTE_RE, "")
    .replace(LIST_MARKER_RE, "");
  if (source.includes("<")) {
    source = stripHtmlTags(source);
  }
  // Underscore emphasis and entity decoding run after tag stripping, so
  // decoded entities are never re-scanned as tags and underscore rules see
  // the same characters the tag pass saw.
  if (source.includes("_")) {
    source = stripUnderscoreEmphasis(source, UNDERSCORE_3_RE);
    source = stripUnderscoreEmphasis(source, UNDERSCORE_2_RE);
    source = stripUnderscoreEmphasis(source, UNDERSCORE_1_RE);
  }
  // Strict decoding requires the closing semicolon, as CommonMark does, and maps
  // &#0; to U+FFFD, so an entity cannot forge the \0N\0 code-span placeholder.
  if (source.includes("&")) {
    source = decodeHTMLStrict(source);
  }
  source = source
    .replace(WHITESPACE_COLLAPSE_RE, " ")
    .trim()
    .replace(SPACE_BEFORE_PUNCT_RE, "$1");
  if (code.length === 0) {
    return source;
  }
  return source
    .replace(PLACEHOLDER_RE, (_, index: string) => code[Number(index)] ?? "")
    .trim();
}
