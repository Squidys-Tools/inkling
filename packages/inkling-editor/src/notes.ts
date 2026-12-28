const CRLF_RE = /\r\n?/gu;
const LEADING_BLANK_LINES_RE = /^(?:[ \t]*\n)+/u;
const TRAILING_BLANK_LINES_RE = /(?:\n[ \t]*)+$/u;
const FENCE_START_RE = /^[ \t]*(?:```|~~~)/u;
const TRIMMED_FENCE_RE = /^(?:```|~~~)/u;
const HEADING_PREFIX_RE = /^#{1,6}\s+/u;
const LEADING_NEWLINES_RE = /^\n+/u;

function normalizeLineEndings(value: string): string {
  return value.includes("\r") ? value.replace(CRLF_RE, "\n") : value;
}

export function normalizeNoteBody(value: string): string {
  const normalized = normalizeLineEndings(value);
  if (normalized.trim() === "") return "";
  // Trim only leading/trailing blank lines outside content so fenced code blocks
  // with internal blank lines or leading indentation stay intact.
  const withoutBlankEdges = normalized
    .replace(LEADING_BLANK_LINES_RE, "")
    .replace(TRAILING_BLANK_LINES_RE, "");
  return FENCE_START_RE.test(withoutBlankEdges)
    ? withoutBlankEdges.trimEnd()
    : withoutBlankEdges.trim();
}

function matchTitleHeading(firstLineRaw: string, title: string): string | undefined {
  const firstLine = firstLineRaw.trim();
  if (!firstLine || TRIMMED_FENCE_RE.test(firstLine)) return undefined;
  const normalizedTitle = title.trim();
  if (!normalizedTitle) return undefined;
  const heading = firstLine.replace(HEADING_PREFIX_RE, "").trim();
  return heading.toLocaleLowerCase() === normalizedTitle.toLocaleLowerCase() ? firstLine : undefined;
}

// Extracts only the first line of `markdown` so callers that only need the title
// heading avoid normalizing or slicing the rest of the document.
function extractTitleHeading(markdown: string, title: string): string | undefined {
  if (!markdown || !title.trim()) return undefined;
  const lfIndex = markdown.indexOf("\n");
  const crIndex = markdown.indexOf("\r");
  let firstLineEnd: number;
  if (lfIndex === -1) firstLineEnd = crIndex;
  else if (crIndex === -1) firstLineEnd = lfIndex;
  else firstLineEnd = Math.min(lfIndex, crIndex);
  const firstLineRaw = firstLineEnd === -1 ? markdown : markdown.slice(0, firstLineEnd);
  return matchTitleHeading(firstLineRaw, title);
}

// A stored note body repeats the item's title as its first heading, so the
// editor and the card show it once. Every read and write path splits it apart
// the same way, and `titleHeading` is `undefined` when the stored body does not
// open with the title, so a caller never re-attaches a heading it did not find.
function splitNoteBody(markdown: string, title: string) {
  const normalized = normalizeLineEndings(markdown);
  const firstLineEnd = normalized.indexOf("\n");
  const firstLineRaw = firstLineEnd === -1 ? normalized : normalized.slice(0, firstLineEnd);
  const titleHeading = matchTitleHeading(firstLineRaw, title);
  if (titleHeading === undefined) return { titleHeading: undefined, body: normalized };
  const body =
    firstLineEnd === -1 ? "" : normalized.slice(firstLineEnd).replace(LEADING_NEWLINES_RE, "");
  return { titleHeading, body };
}

export function noteBodyForEditor(markdown: string, title: string): string {
  return splitNoteBody(markdown, title).body;
}

export function noteBodyForStorage(markdown: string, title: string, editedBody: string): string {
  const normalizedBody = normalizeNoteBody(editedBody);
  // An emptied note has nothing to save. Re-attaching the title heading first
  // would leave a body that is only a title, which the library refuses to index
  // as text, so emptiness is decided on what the user actually left behind.
  if (!normalizedBody) return "";
  const titleHeading = extractTitleHeading(markdown, title);
  return titleHeading === undefined
    ? normalizedBody
    : `${titleHeading}\n\n${normalizedBody}`;
}
