import { normalizeHttpUrl, tryParseHttpUrl, urlKey } from "./url.ts";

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

/** Reads an export, or answers null when the text is none of the formats above. */
export function parseLinkImport(text: string, fileName = ""): LinkImport | null {
  const content = stripBom(text);
  const head = content.slice(0, 4_096);
  if (NETSCAPE_SIGNATURE.test(head) || POCKET_HTML_SIGNATURE.test(head))
    return collect(
      NETSCAPE_SIGNATURE.test(head) ? "bookmarks" : "pocket",
      bookmarkEntries(content),
    );
  if (/\.html?$/iu.test(fileName) && /<a\s[^>]*href\s*=/iu.test(content))
    return collect("bookmarks", bookmarkEntries(content));
  const rows = parseCsv(content);
  const source = csvSource(rows[0]);
  if (source) return collect(source, csvEntries(source, rows));
  const urls = urlListEntries(content);
  return urls ? collect("urls", urls) : null;
}

type Entry = Omit<ImportedLink, "tags" | "folder"> & { tags: string[]; folder: string[] };

// One link per page: a link filed twice keeps its first title, date and folder, and gains the
// other's tags and note.
function collect(source: LinkImportSource, entries: Iterable<Entry>): LinkImport {
  const byKey = new Map<string, ImportedLink>();
  let skipped = 0;
  for (const entry of entries) {
    const url = safeUrl(entry.url);
    const key = url && urlKey(url);
    if (!url || !key) {
      skipped++;
      continue;
    }
    const held = byKey.get(key);
    if (held) {
      skipped++;
      held.tags = uniqueTags([...held.tags, ...entry.tags]);
      if (held.folder.length === 0) held.folder = folderPath(entry.folder);
      if (entry.note && !held.note?.includes(entry.note))
        held.note = clip(held.note ? `${held.note}\n\n${entry.note}` : entry.note, MAX_NOTE);
      continue;
    }
    if (byKey.size >= MAX_IMPORT_LINKS) {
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

function safeUrl(value: string) {
  const trimmed = value.trim();
  if (!trimmed || trimmed.length > 8_192 || /[\u0000-\u001f\u007f\s]/u.test(trimmed)) return null;
  // Only a scheme-less bare host is given https; `javascript:` and friends stay refused.
  const parsed = tryParseHttpUrl(trimmed, { allowPrivateNetwork: true });
  return parsed ? normalizeHttpUrl(parsed.toString()) : null;
}

function uniqueTags(tags: Iterable<string>) {
  const seen = new Set<string>();
  const kept: string[] = [];
  for (const raw of tags) {
    const tag = cleanText(raw, MAX_LABEL);
    if (!tag || seen.has(tag.toLowerCase())) continue;
    seen.add(tag.toLowerCase());
    kept.push(tag);
    if (kept.length >= MAX_LABELS) break;
  }
  return kept;
}

const folderPath = (names: readonly string[]) =>
  names.flatMap((name) => cleanText(name, MAX_LABEL) ?? []).slice(0, MAX_LABELS);

const cleanText = (value: string | undefined, max: number) => {
  const text = value
    ?.replace(/[\u0000-\u001f\u007f]+/gu, " ")
    .replace(/\s+/gu, " ")
    .trim();
  return text ? clip(text, max) : undefined;
};

const cleanNote = (value: string | undefined) => {
  const text = value
    ?.replace(/[\u0000-\u0009\u000b-\u001f\u007f]+/gu, " ")
    .replace(/[ \t]+/gu, " ")
    .replace(/\n{3,}/gu, "\n\n")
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
  if (/^\d+(\.\d+)?$/u.test(text)) {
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
  return text.replace(/&(#x[0-9a-f]{1,6}|#\d{1,7}|[a-z]{2,8});?/giu, (match, name: string) => {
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

const htmlText = (html: string) => decodeEntities(html.replace(/<[^>]*>/gu, " "));

function attributes(source: string) {
  const found = new Map<string, string>();
  for (const match of source.matchAll(/([a-z_:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))/giu))
    if (match[1]) found.set(match[1].toLowerCase(), decodeEntities(match[2] ?? match[3] ?? match[4] ?? ""));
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
  const tag = /<(\/?)(dl|h3|a|dd|dt|ul|ol|h1)\b([^>]*)>/giu;
  const entries: Entry[] = [];
  const folders: (string | null)[] = [];
  let pendingFolder: string | null = null;
  let last: Entry | null = null;
  for (let match = tag.exec(html); match; match = tag.exec(html)) {
    const closing = match[1] === "/";
    const name = (match[2] ?? "").toLowerCase();
    const after = tag.lastIndex;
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
      const folder = textUntil(html, after, /<\/h[13]\s*>/giu, 2_000).trim();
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
      const note = last && textUntil(html, after, /<(?:dt|dl|\/dl|dd|h3)\b/giu, MAX_NOTE).trim();
      if (last && note) last.note = note;
      continue;
    }
    if (name !== "a") continue;
    const attrs = attributes(match[3] ?? "");
    const href = attrs.get("href");
    last = href
      ? {
          url: href,
          title: textUntil(html, after, /<\/a\s*>/giu, MAX_TITLE * 4),
          savedAt: importedTime(attrs.get("add_date") ?? attrs.get("time_added")),
          folder: folders.filter((folder): folder is string => folder !== null),
          tags: (attrs.get("tags") ?? "").split(","),
        }
      : null;
    if (last) entries.push(last);
    tag.lastIndex = after;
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
  const firstLine = head.split(/\r?\n/u, 1)[0] ?? "";
  return parseCsv(firstLine, 1)[0];
}

const headerOf = (row: string[] | undefined) =>
  (row ?? []).map((name) => name.trim().toLowerCase());

function csvSource(row: string[] | undefined): LinkImportSource | null {
  const header = new Set(headerOf(row));
  const has = (...names: string[]) => names.every((name) => header.has(name));
  if (has("url", "time_added") && (header.has("status") || header.has("tags"))) return "pocket";
  if (has("url", "folder", "created") && (header.has("excerpt") || header.has("highlights")))
    return "raindrop";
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
  const tagSeparator = source === "pocket" ? /\|/u : /[,|]/u;
  for (const row of rows.slice(1)) {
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
  const lines = text
    .split(/\r?\n/u)
    .map((line) => line.trim())
    .filter((line) => line && !line.startsWith("#"));
  let validCount = 0;
  for (const line of lines) {
    if (!/\s/u.test(line) && safeUrl(line)) validCount++;
  }
  if (validCount === 0 || validCount * 2 < lines.length) return null;
  return lines.map((line) => ({ url: line, tags: [], folder: [] }));
}
