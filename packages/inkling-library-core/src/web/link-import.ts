import { hasUnsafeUrlInput, tryParseHttpUrl, urlKeyFromParsed } from "./url.ts";

/**
 * Reads the link lists other apps export: browser bookmarks (Netscape HTML, which Raindrop,
 * Pinboard and Pocket's older export also write), Pocket, Raindrop and Instapaper CSV, and a
 * plain list of URLs. Every file is untrusted: only http(s) URLs without credentials come out,
 * and nothing in a file is ever run or rendered.
 */

export type LinkImportSource = "bookmarks" | "pocket" | "raindrop" | "instapaper" | "csv" | "urls";

export type ImportedLink = {
  url: string;
  title?: string;
  /** When the user saved it in the other app, in milliseconds. */
  savedAt?: number;
  /** Its tags there. */
  tags: string[];
  /** The folder it was filed in there, outermost first: `["Reading", "Design"]`. */
  folder: string[];
  /** Words the user wrote about it there: a Raindrop note, a Pinboard description, highlights. */
  note?: string;
};

export type LinkImport = {
  source: LinkImportSource;
  links: ImportedLink[];
  /** Entries left out: not a web link, a repeat of one already read, or past the limit. */
  skipped: number;
};

/** The name each source goes by in the interface. */
export const linkImportSourceName: Record<LinkImportSource, string> = {
  bookmarks: "your bookmarks",
  pocket: "Pocket",
  raindrop: "Raindrop",
  instapaper: "Instapaper",
  csv: "the spreadsheet",
  urls: "the list",
};

export const MAX_IMPORT_LINKS = 50_000;
/** Maximum number of links submitted in a single link-import batch. */
export const MAX_IMPORT_BATCH_SIZE = 5_000;
/** Maximum raw candidate entries scanned before halting untrusted import parsing. */
export const MAX_RAW_IMPORT_ENTRIES = MAX_IMPORT_LINKS * 2;
/** Larger than any real export of a link list. */
export const MAX_IMPORT_FILE_BYTES = 64 * 1024 * 1024;
const MAX_TITLE = 1_000;
const MAX_LABEL = 100;
const MAX_LABELS = 30;
const MAX_NOTE = 10_000;

// Folders every browser makes, which say nothing about the links filed in them.
const ROOT_FOLDERS = new Set([
  "bookmarks",
  "bookmarks bar",
  "bookmarks toolbar",
  "bookmarks menu",
  "favorites bar",
  "favorites",
  "other bookmarks",
  "other favorites",
  "mobile bookmarks",
  "unsorted",
  "imported",
]);

const NETSCAPE_SIGNATURE = /<!DOCTYPE\s+NETSCAPE-Bookmark-file/iu;
// Pocket's older export: a page of `<a href time_added tags>` lists.
const POCKET_HTML_SIGNATURE = /<title>\s*Pocket Export\s*<\/title>/iu;
const HTML_FILENAME_RE = /\.html?$/iu;
const ANCHOR_HREF_RE = /<a\s[^>]*href\s*=/iu;
const UNSAFE_URL_CHARS_RE = /[\u0000-\u001f\u007f\s]/u;
const CLEAN_TEXT_CTRL_RE = /[\u0000-\u001f\u007f]+/gu;
const CLEAN_TEXT_WS_RE = /\s+/gu;
const CLEAN_NOTE_CTRL_RE = /[\u0000-\u0009\u000b-\u001f\u007f]+/gu;
const CLEAN_NOTE_SPACE_RE = /[ \t]+/gu;
const CLEAN_NOTE_NL_RE = /\n{3,}/gu;
const NUMERIC_TIME_RE = /^\d+(?:\.\d+)?$/u;
const ENTITY_RE = /&(#x[0-9a-f]{1,6}|#\d{1,7}|[a-z]{2,8});?/giu;
const HTML_TAG_RE = /<[^>]*>/gu;
const ATTR_RE = /([a-z_:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))/giu;
const BOOKMARK_TAG_RE = /<(\/?)(dl|h3|a|dd|dt|ul|ol|h1)\b([^>]*)>/giu;
const CLOSE_HEADING_RE = /<\/h[13]\s*>/giu;
const DD_END_RE = /<(?:dt|dl|\/dl|dd|h3)\b/giu;
const CLOSE_ANCHOR_RE = /<\/a\s*>/giu;
const POCKET_TAG_SEP_RE = /\|/u;
const DEFAULT_TAG_SEP_RE = /[,|]/u;

/**
 * The source a file is recognisably an export of, from its first bytes, or null. A plain list
 * of URLs and an unknown CSV are not recognised here: they are imported only when the user
 * picks them to import, never when dropped, where they may be meant as files to keep.
 */
export function recogniseLinkExport(text: string): LinkImportSource | null {
  const head = stripBom(text.slice(0, 4_096));
  if (NETSCAPE_SIGNATURE.test(head)) return "bookmarks";
  if (POCKET_HTML_SIGNATURE.test(head)) return "pocket";
  const csv = csvSource(parseCsvHeader(head));
  return csv === "csv" ? null : csv;
}

/** Caps an array of imported links to `maxBatchSize` (default `MAX_IMPORT_BATCH_SIZE`). */
export function capLinkImportBatch<T>(
  links: readonly T[],
  maxBatchSize = MAX_IMPORT_BATCH_SIZE,
): T[] {
  const limit = Math.max(0, Math.min(maxBatchSize, MAX_IMPORT_LINKS));
  return links.length <= limit ? [...links] : links.slice(0, limit);
}

/** Reads an export, or answers null when the text is oversized or none of the formats above. */
export function parseLinkImport(
  text: string,
  fileName = "",
  maxLinks = MAX_IMPORT_LINKS,
): LinkImport | null {
  if (text.length > MAX_IMPORT_FILE_BYTES) return null;
  const effectiveMax = Math.max(0, Math.min(maxLinks, MAX_IMPORT_LINKS));
  const content = stripBom(text);
  const head = content.slice(0, 4_096);
  const isNetscape = NETSCAPE_SIGNATURE.test(head);
  if (isNetscape || POCKET_HTML_SIGNATURE.test(head)) {
    return collect(isNetscape ? "bookmarks" : "pocket", bookmarkEntries(content), effectiveMax);
  }
  if (HTML_FILENAME_RE.test(fileName) && ANCHOR_HREF_RE.test(content)) {
    return collect("bookmarks", bookmarkEntries(content), effectiveMax);
  }
  const rows = parseCsv(content);
  const source = csvSource(rows[0]);
  if (source) return collect(source, csvEntries(source, rows), effectiveMax);
  const urls = urlListEntries(content);
  return urls ? collect("urls", urls, effectiveMax) : null;
}

type ResolvedUrl = { url: string; key: string };

type Entry = Omit<ImportedLink, "tags" | "folder"> & {
  tags: string[];
  folder: string[];
  resolved?: ResolvedUrl | null;
};

// One link per page: a link filed twice keeps its first title, date and folder, and gains the
// other's tags and note.
function collect(
  source: LinkImportSource,
  entries: Iterable<Entry>,
  maxLinks = MAX_IMPORT_LINKS,
): LinkImport {
  const byKey = new Map<string, ImportedLink>();
  let skipped = 0;
  for (const entry of entries) {
    const resolved = entry.resolved !== undefined ? entry.resolved : resolveSafeUrl(entry.url);
    if (!resolved) {
      skipped++;
      continue;
    }
    const { url, key } = resolved;
    const held = byKey.get(key);
    if (held) {
      skipped++;
      held.tags = uniqueTags([...held.tags, ...entry.tags]);
      if (held.folder.length === 0) held.folder = folderPath(entry.folder);
      if (entry.note && !held.note?.includes(entry.note)) {
        held.note = clip(held.note ? `${held.note}\n\n${entry.note}` : entry.note, MAX_NOTE);
      }
      continue;
    }
    if (byKey.size >= maxLinks) {
      skipped++;
      continue;
    }
    const title = cleanText(entry.title, MAX_TITLE);
    const note = cleanNote(entry.note);
    byKey.set(key, {
      url,
      // A title that is only the address is no title: the page's own fills in later.
      ...(title && title !== url && title !== entry.url.trim() ? { title } : {}),
      ...(entry.savedAt !== undefined ? { savedAt: entry.savedAt } : {}),
      tags: uniqueTags(entry.tags),
      folder: folderPath(entry.folder),
      ...(note ? { note } : {}),
    });
  }
  return { source, links: [...byKey.values()], skipped };
}

// Parses and validates a link in a single URL parse, returning both the hash-free
// normalized URL string and its canonical deduplication key.
function resolveSafeUrl(value: string): ResolvedUrl | null {
  const trimmed = value.trim();
  if (
    !trimmed ||
    trimmed.length > 8_192 ||
    UNSAFE_URL_CHARS_RE.test(trimmed) ||
    hasUnsafeUrlInput(trimmed)
  ) {
    return null;
  }
  // Only a scheme-less bare host is given https; non-http(s) schemes stay refused.
  const parsed = tryParseHttpUrl(trimmed, { allowPrivateNetwork: true });
  if (!parsed || (parsed.protocol !== "http:" && parsed.protocol !== "https:")) return null;
  parsed.hash = "";
  return { url: parsed.toString(), key: urlKeyFromParsed(parsed) };
}

function uniqueTags(tags: Iterable<string>) {
  const seen = new Set<string>();
  const kept: string[] = [];
  for (const raw of tags) {
    const tag = cleanText(raw, MAX_LABEL);
    if (!tag) continue;
    const lower = tag.toLowerCase();
    if (seen.has(lower)) continue;
    seen.add(lower);
    kept.push(tag);
    if (kept.length >= MAX_LABELS) break;
  }
  return kept;
}

const folderPath = (names: readonly string[]) =>
  names.flatMap((name) => cleanText(name, MAX_LABEL) ?? []).slice(0, MAX_LABELS);

const cleanText = (value: string | undefined, max: number) => {
  const text = value?.replace(CLEAN_TEXT_CTRL_RE, " ").replace(CLEAN_TEXT_WS_RE, " ").trim();
  return text ? clip(text, max) : undefined;
};

const cleanNote = (value: string | undefined) => {
  const text = value
    ?.replace(CLEAN_NOTE_CTRL_RE, " ")
    .replace(CLEAN_NOTE_SPACE_RE, " ")
    .replace(CLEAN_NOTE_NL_RE, "\n\n")
    .trim();
  return text ? clip(text, MAX_NOTE) : undefined;
};

const clip = (text: string, max: number) => (text.length > max ? text.slice(0, max).trim() : text);

const stripBom = (text: string) => (text.charCodeAt(0) === 0xfeff ? text.slice(1) : text);

/**
 * A time as other apps write it: Unix seconds (Pocket, Instapaper, browsers), milliseconds or
 * microseconds (some browsers), or an ISO date (Raindrop). A time before 1990 or in the future
 * is no saved date.
 */
export function importedTime(value: string | undefined, now = Date.now()) {
  const text = value?.trim();
  if (!text) return undefined;
  let millis: number;
  if (NUMERIC_TIME_RE.test(text)) {
    const n = Number(text);
    millis = n > 1e14 ? n / 1000 : n > 1e11 ? n : n * 1000;
  } else millis = Date.parse(text);
  millis = Math.round(millis);
  return Number.isFinite(millis) && millis >= Date.UTC(1990, 0, 1) && millis <= now + 86_400_000
    ? millis
    : undefined;
}

const NAMED_ENTITIES: Record<string, string> = {
  amp: "&",
  lt: "<",
  gt: ">",
  quot: '"',
  apos: "'",
  nbsp: " ",
  ndash: "–",
  mdash: "—",
  hellip: "…",
  lsquo: "‘",
  rsquo: "’",
  ldquo: "“",
  rdquo: "”",
  laquo: "«",
  raquo: "»",
  copy: "©",
  reg: "®",
  trade: "™",
  middot: "·",
  bull: "•",
};

function decodeEntities(text: string) {
  if (!text.includes("&")) return text;
  return text.replace(ENTITY_RE, (match, name: string) => {
    if (name[0] === "#") {
      const code =
        name[1] === "x" || name[1] === "X"
          ? Number.parseInt(name.slice(2), 16)
          : Number.parseInt(name.slice(1), 10);
      return code > 0 && code <= 0x10ffff && (code < 0xd800 || code > 0xdfff)
        ? String.fromCodePoint(code)
        : "\ufffd";
    }
    return NAMED_ENTITIES[name.toLowerCase()] ?? match;
  });
}

const htmlText = (html: string) =>
  decodeEntities(html.includes("<") ? html.replace(HTML_TAG_RE, " ") : html);

function attributes(source: string) {
  const found = new Map<string, string>();
  ATTR_RE.lastIndex = 0;
  for (let match = ATTR_RE.exec(source); match; match = ATTR_RE.exec(source)) {
    if (match[1]) {
      found.set(match[1].toLowerCase(), decodeEntities(match[2] ?? match[3] ?? match[4] ?? ""));
    }
  }
  return found;
}

// Where `pattern` (global) next matches at or after `from`, or -1.
function indexFrom(text: string, pattern: RegExp, from: number) {
  pattern.lastIndex = from;
  return pattern.exec(text)?.index ?? -1;
}

const textUntil = (html: string, from: number, end: RegExp, max: number) => {
  const stop = indexFrom(html, end, from);
  return htmlText(html.slice(from, stop < 0 ? from + max : Math.min(stop, from + max)));
};

/**
 * Walks the tags that carry bookmarks. An `<H3>` names the folder the next `<DL>` opens, a
 * `<DD>` after a link is its description. Unclosed and stray tags are tolerated, as browsers
 * write them: depth never goes below the root, and text ends at the next tag of interest.
 * Every search starts where the last stopped, so a huge file is read once.
 */
function bookmarkEntries(html: string): Entry[] {
  BOOKMARK_TAG_RE.lastIndex = 0;
  const entries: Entry[] = [];
  const folders: (string | null)[] = [];
  let pendingFolder: string | null = null;
  let last: Entry | null = null;
  for (let match = BOOKMARK_TAG_RE.exec(html); match; match = BOOKMARK_TAG_RE.exec(html)) {
    const closing = match[1] === "/";
    const name = (match[2] ?? "").toLowerCase();
    const after = BOOKMARK_TAG_RE.lastIndex;
    if (name === "dl" || name === "ul" || name === "ol") {
      if (closing) folders.pop();
      else {
        folders.push(pendingFolder);
        pendingFolder = null;
      }
      continue;
    }
    if (closing) continue;
    if (name === "h3" || name === "h1") {
      const folder = textUntil(html, after, CLOSE_HEADING_RE, 2_000).trim();
      const attrs = attributes(match[3] ?? "");
      const isRoot =
        name === "h1" ||
        attrs.has("personal_toolbar_folder") ||
        attrs.has("unfiled_bookmarks_folder") ||
        ROOT_FOLDERS.has(folder.toLowerCase());
      pendingFolder = isRoot ? null : folder || null;
      // Pocket's export heads each list with an `<h1>`; its lists hold no folders.
      if (name === "h1") folders.length = 0;
      last = null;
      continue;
    }
    if (name === "dd") {
      const note = last && textUntil(html, after, DD_END_RE, MAX_NOTE).trim();
      if (last && note) last.note = note;
      continue;
    }
    if (name !== "a") continue;
    const attrs = attributes(match[3] ?? "");
    const href = attrs.get("href");
    last = href
      ? {
          url: href,
          title: textUntil(html, after, CLOSE_ANCHOR_RE, MAX_TITLE * 4),
          savedAt: importedTime(attrs.get("add_date") ?? attrs.get("time_added")),
          folder: folders.filter((folder): folder is string => folder !== null),
          tags: (attrs.get("tags") ?? "").split(","),
        }
      : null;
    if (last) {
      entries.push(last);
      if (entries.length >= MAX_RAW_IMPORT_ENTRIES) break;
    }
    BOOKMARK_TAG_RE.lastIndex = after;
  }
  return entries;
}

/**
 * RFC 4180 CSV: quoted fields may hold commas, doubled quotes and line breaks. A stray quote
 * inside an unquoted field is kept as text. Rows past the link limit are not read.
 */
export function parseCsv(text: string, maxRows = MAX_IMPORT_LINKS * 2 + 1) {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = "";
  let quoted = false;
  let i = 0;
  const endField = () => {
    row.push(field);
    field = "";
  };
  const endRow = () => {
    endField();
    if (row.length > 1 || row[0] !== "") rows.push(row);
    row = [];
  };
  while (i < text.length && rows.length < maxRows) {
    const char = text[i];
    if (quoted) {
      if (char === '"') {
        if (text[i + 1] === '"') {
          field += '"';
          i += 2;
          continue;
        }
        quoted = false;
      } else field += char;
      i++;
      continue;
    }
    if (char === '"' && field === "") quoted = true;
    else if (char === ",") endField();
    else if (char === "\n" || char === "\r") {
      endRow();
      if (char === "\r" && text[i + 1] === "\n") i++;
    } else field += char;
    i++;
  }
  if (rows.length < maxRows && (field !== "" || row.length > 0)) endRow();
  return rows;
}

function parseCsvHeader(head: string) {
  const nl = head.indexOf("\n");
  const rawLine = nl === -1 ? head : head.slice(0, nl);
  const firstLine = rawLine.endsWith("\r") ? rawLine.slice(0, -1) : rawLine;
  return parseCsv(firstLine, 1)[0];
}

const headerOf = (row: string[] | undefined) =>
  (row ?? []).map((name) => name.trim().toLowerCase());

function csvSource(row: string[] | undefined): LinkImportSource | null {
  const header = new Set(headerOf(row));
  const has = (...names: string[]) => names.every((name) => header.has(name));
  if (has("url", "time_added") && (header.has("status") || header.has("tags"))) return "pocket";
  if (has("url", "folder", "created") && (header.has("excerpt") || header.has("highlights"))) {
    return "raindrop";
  }
  if (has("url", "title", "selection", "folder", "timestamp")) return "instapaper";
  if (header.has("url") || header.has("href") || header.has("link")) return "csv";
  return null;
}

function* csvEntries(source: LinkImportSource, rows: string[][]): Generator<Entry> {
  const header = headerOf(rows[0]);
  const column = (...names: string[]) => {
    for (const name of names) {
      const index = header.indexOf(name);
      if (index >= 0) return index;
    }
    return -1;
  };
  const url = column("url", "href", "link");
  const title = column("title", "name");
  const time = column("time_added", "created", "timestamp", "add_date", "date", "created_at");
  const tags = column("tags", "tag");
  const folder = column("folder", "collection");
  const notes = [column("note", "notes", "description"), column("highlights", "selection")];
  // Pocket separates tags with `|`; Raindrop, Instapaper and the rest with commas.
  const tagSeparator = source === "pocket" ? POCKET_TAG_SEP_RE : DEFAULT_TAG_SEP_RE;
  for (let rowIndex = 1; rowIndex < rows.length; rowIndex++) {
    const row = rows[rowIndex]!;
    const cell = (index: number) => (index >= 0 ? (row[index] ?? "") : "");
    // Instapaper writes nested folders as `Parent/Child`, Raindrop as `Parent / Child`.
    const folders = cell(folder)
      .split("/")
      .map((name) => name.trim())
      .filter((name) => name && !ROOT_FOLDERS.has(name.toLowerCase()));
    const note = notes
      .map((index) => cell(index).trim())
      .filter(Boolean)
      .join("\n\n");
    yield {
      url: cell(url),
      title: cell(title),
      savedAt: importedTime(cell(time)),
      folder: folders,
      tags: cell(tags).split(tagSeparator),
      ...(note ? { note } : {}),
    };
  }
}

// One URL per line; blank lines and `#` comments are ignored. The text is a list only when at
// least half its other lines are web links, so prose with a link in it is not one.
function urlListEntries(text: string): Entry[] | null {
  const entries: Entry[] = [];
  let validCount = 0;
  let start = 0;
  const len = text.length;
  while (start <= len) {
    const nl = text.indexOf("\n", start);
    const end = nl === -1 ? len : nl;
    const rawEnd = end > start && text.charCodeAt(end - 1) === 0x0d ? end - 1 : end;
    if (rawEnd > start) {
      const line = text.slice(start, rawEnd).trim();
      if (line.length > 0 && line.charCodeAt(0) !== 0x23) {
        const resolved = resolveSafeUrl(line);
        if (resolved) validCount++;
        entries.push({ url: line, tags: [], folder: [], resolved });
        if (entries.length >= MAX_RAW_IMPORT_ENTRIES) break;
      }
    }
    if (nl === -1) break;
    start = nl + 1;
  }
  if (validCount === 0 || validCount * 2 < entries.length) return null;
  return entries;
}
