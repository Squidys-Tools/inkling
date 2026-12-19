// The search field's small grammar. The library, Smart Spaces and the web preview all read
// a query through parseSearchQuery, so `type:note` means the same thing in each.
import { SEARCH_KINDS, type ItemKind, type SearchKind } from "@inkling/contracts/item-kinds";

export { SEARCH_KINDS, type SearchKind };

/** The source label screenshot capture and folder import give a screenshot. */
export const SCREENSHOT_SOURCE_LABEL = "Screenshots";

/** A span of saved dates: the current or a past day, week, month or year, a month by name, or a year. */
export type SearchDate =
  | { span: "day" | "week" | "month" | "year"; back: number }
  | { month: number; year?: number }
  | { year: number };

export type SearchFilters = {
  kinds: SearchKind[];
  sites: string[];
  dates: SearchDate[];
};

type Filter =
  | { field: "kind"; kind: SearchKind }
  | { field: "site"; site: string }
  | { field: "date"; date: SearchDate };

/** One run of the query as typed, and the filter it stands for when it is a token. */
export type SearchPart = { raw: string; filter?: Filter };

export type ParsedSearch = { text: string; filters: SearchFilters; parts: SearchPart[] };

/** The token each kind's browse chip writes, which reads back as that kind. */
export const kindToken: Record<SearchKind, string> = {
  Image: "type:image",
  Screenshot: "type:screenshot",
  Article: "type:article",
  Note: "type:note",
  Quote: "type:quote",
  PDF: "type:pdf",
  Video: "type:video",
  Post: "type:post",
  Book: "type:book",
  File: "type:file",
};

const kindWords: Record<SearchKind, string[]> = {
  Image: ["image", "images", "photo", "photos", "picture", "pictures", "pic", "pics"],
  Screenshot: ["screenshot", "screenshots"],
  Article: ["article", "articles", "link", "links", "page", "pages"],
  Note: ["note", "notes"],
  Quote: ["quote", "quotes"],
  PDF: ["pdf", "pdfs"],
  Video: ["video", "videos"],
  Post: ["post", "posts", "tweet", "tweets"],
  Book: ["book", "books"],
  File: ["file", "files"],
};
const kindAlias = new Map(
  SEARCH_KINDS.flatMap((kind) => kindWords[kind].map((word) => [word, kind] as const)),
);

/** The kind a word names ("photos", "PDF"), or null. */
export const searchKindOf = (value: string) => kindAlias.get(value.trim().toLowerCase()) ?? null;

const months = [
  "january",
  "february",
  "march",
  "april",
  "may",
  "june",
  "july",
  "august",
  "september",
  "october",
  "november",
  "december",
];
const spans = ["day", "week", "month", "year"] as const;

// A month's full name or its first three letters, and "sept".
function monthOf(word: string) {
  if (word === "sept") return 9;
  const index = months.findIndex((month) => month === word || month.slice(0, 3) === word);
  return index < 0 ? null : index + 1;
}

/** A date phrase ("today", "last week", "march", "march 2025", "2025-03", "2025"), or null. */
export function parseSearchDate(value: string): SearchDate | null {
  const words = value
    .trim()
    .toLowerCase()
    .split(/[\s_-]+/u)
    .filter(Boolean);
  const [first, second, third] = words;
  if (!first || third !== undefined) return null;
  if (second === undefined) {
    if (first === "today") return { span: "day", back: 0 };
    if (first === "yesterday") return { span: "day", back: 1 };
    const month = monthOf(first);
    if (month) return { month };
    if (/^(19|20)\d\d$/u.test(first)) return { year: Number(first) };
    return null;
  }
  const span = spans.find((unit) => unit === second);
  if (span && span !== "day" && (first === "this" || first === "last"))
    return { span, back: first === "this" ? 0 : 1 };
  if (/^(19|20)\d\d$/u.test(first)) {
    const month = /^\d\d?$/u.test(second) ? Number(second) : null;
    return month && month >= 1 && month <= 12 ? { month, year: Number(first) } : null;
  }
  const month = monthOf(first);
  return month && /^(19|20)\d\d$/u.test(second) ? { month, year: Number(second) } : null;
}

/** A bare domain from what follows `site:` ("https://www.Example.com/a" is example.com), or null. */
export function normalizeSite(value: string) {
  const site = value
    .trim()
    .toLowerCase()
    .replace(/^[a-z][a-z\d+.-]*:\/\//u, "")
    .replace(/[/?#].*$/u, "")
    .replace(/:\d+$/u, "")
    .replace(/^www\./u, "")
    .replace(/\.$/u, "");
  return /^[a-z\d](?:[a-z\d.-]*[a-z\d])?$/u.test(site) && !site.includes("..") ? site : null;
}

function tokenFilter(raw: string): Filter | null {
  const match = /^(type|kind|site|date):(.+)$/iu.exec(raw);
  if (!match) return null;
  const value = match[2].replaceAll('"', "");
  switch (match[1].toLowerCase()) {
    case "site": {
      const site = normalizeSite(value);
      return site ? { field: "site", site } : null;
    }
    case "date": {
      const date = parseSearchDate(value);
      return date ? { field: "date", date } : null;
    }
    default: {
      const kind = searchKindOf(value);
      return kind ? { field: "kind", kind } : null;
    }
  }
}

// Whitespace separates runs except inside double quotes, so `"type:note"` and
// `date:"last week"` each stay one run.
function runs(query: string) {
  const found: string[] = [];
  let at = 0;
  while (at < query.length) {
    if (/\s/u.test(query[at])) {
      at += 1;
      continue;
    }
    const start = at;
    let quoted = false;
    while (at < query.length && (quoted || !/\s/u.test(query[at]))) {
      if (query[at] === '"') quoted = !quoted;
      at += 1;
    }
    found.push(query.slice(start, at));
  }
  return found;
}

/**
 * Words for text search, and filters from `type:`/`kind:`, `site:` and `date:` tokens.
 * A bare "this week", "last month" or "last year" is a date too; "today" and month names
 * stay words unless after `date:`, since people search for them. A run that does not
 * parse, or any quoted run, stays a word.
 */
export function parseSearchQuery(query: string): ParsedSearch {
  const parts: SearchPart[] = [];
  const all = runs(query);
  for (let index = 0; index < all.length; index += 1) {
    const raw = all[index];
    const next = all[index + 1];
    if (next && /^(this|last)$/iu.test(raw) && /^(week|month|year)$/iu.test(next)) {
      const date = parseSearchDate(`${raw} ${next}`)!;
      parts.push({ raw: `${raw} ${next}`, filter: { field: "date", date } });
      index += 1;
      continue;
    }
    const filter = raw.startsWith('"') ? null : tokenFilter(raw);
    parts.push(filter ? { raw, filter } : { raw });
  }
  const filters: SearchFilters = { kinds: [], sites: [], dates: [] };
  for (const { filter } of parts) {
    if (filter?.field === "kind" && !filters.kinds.includes(filter.kind))
      filters.kinds.push(filter.kind);
    if (filter?.field === "site" && !filters.sites.includes(filter.site))
      filters.sites.push(filter.site);
    if (filter?.field === "date") filters.dates.push(filter.date);
  }
  const text = parts
    .filter((part) => !part.filter)
    .map((part) => part.raw)
    .join(" ");
  return { text, filters, parts };
}

export const hasSearchFilters = ({ kinds, sites, dates }: SearchFilters) =>
  kinds.length + sites.length + dates.length > 0;

/**
 * The query with every token of one field taken out and `token` added after the
 * tokens that remain, before the words, ending in a space for the next word.
 * A browse chip writes its token this way; null removes the field's tokens.
 */
export function setSearchToken(query: string, field: Filter["field"], token: string | null) {
  const { parts } = parseSearchQuery(query);
  const kept = parts.filter((part) => part.filter?.field !== field);
  const tokens = kept.filter((part) => part.filter).map((part) => part.raw);
  const words = kept.filter((part) => !part.filter).map((part) => part.raw);
  const next = [...tokens, ...(token ? [token] : []), ...words].join(" ");
  return next && !words.length ? `${next} ` : next;
}

/** The saved times a date covers, from inclusive to exclusive, in local time at `now`. */
export function searchDateRange(date: SearchDate, now: number) {
  const today = new Date(now);
  const [year, month, day] = [today.getFullYear(), today.getMonth(), today.getDate()];
  const span = (from: Date, to: Date) => ({ from: from.getTime(), to: to.getTime() });
  if ("span" in date) {
    const back = date.back;
    switch (date.span) {
      case "day":
        return span(new Date(year, month, day - back), new Date(year, month, day - back + 1));
      case "week": {
        // Weeks start on Monday.
        const monday = day - ((today.getDay() + 6) % 7) - 7 * back;
        return span(new Date(year, month, monday), new Date(year, month, monday + 7));
      }
      case "month":
        return span(new Date(year, month - back, 1), new Date(year, month - back + 1, 1));
      case "year":
        return span(new Date(year - back, 0, 1), new Date(year - back + 1, 0, 1));
    }
  }
  if ("month" in date) {
    // A month without a year is its latest one that has begun.
    const at = date.year ?? (date.month - 1 <= month ? year : year - 1);
    return span(new Date(at, date.month - 1, 1), new Date(at, date.month, 1));
  }
  return span(new Date(date.year, 0, 1), new Date(date.year + 1, 0, 1));
}

function hostOf(url: string | null | undefined) {
  if (!url) return null;
  try {
    const { protocol, hostname } = new URL(url);
    return protocol === "http:" || protocol === "https:" ? hostname.toLowerCase() : null;
  } catch {
    return null;
  }
}

/** `site:example.com` covers its subdomains; a site with no dot (`site:youtube`) names any of a host's labels. */
function onSite(host: string, site: string) {
  if (host === site || host.endsWith(`.${site}`)) return true;
  return !site.includes(".") && host.split(".").includes(site);
}

export type FilterableItem = {
  /** The kind its card shows, which accounts for video links and X posts. */
  kind: ItemKind;
  sourceUrl: string | null;
  sourceLabel: string | null;
  createdAt: number;
};

/** Whether an item passes every filtered field: any listed kind, any site, any date. */
export function matchesSearchFilters(item: FilterableItem, filters: SearchFilters, now: number) {
  const { kinds, sites, dates } = filters;
  if (
    kinds.length &&
    !kinds.some((kind) =>
      kind === "Screenshot"
        ? item.kind === "Image" && item.sourceLabel === SCREENSHOT_SOURCE_LABEL
        : item.kind === kind,
    )
  )
    return false;
  if (sites.length) {
    const host = hostOf(item.sourceUrl)?.replace(/^www\./u, "");
    if (!host || !sites.some((site) => onSite(host, site))) return false;
  }
  return (
    !dates.length ||
    dates.some((date) => {
      const { from, to } = searchDateRange(date, now);
      return item.createdAt >= from && item.createdAt < to;
    })
  );
}

/**
 * A query with a program's explicit filters added as tokens, or null when one of them
 * is not a kind, domain or date the grammar knows.
 */
export function searchWithFilters(
  query: string,
  { kind, site, date }: { kind?: string; site?: string; date?: string },
) {
  const extra: string[] = [];
  if (kind !== undefined) {
    const known = searchKindOf(kind);
    if (!known) return null;
    extra.push(kindToken[known]);
  }
  if (site !== undefined) {
    const known = normalizeSite(site);
    if (!known) return null;
    extra.push(`site:${known}`);
  }
  if (date !== undefined) {
    if (!parseSearchDate(date)) return null;
    extra.push(`date:"${date.trim()}"`);
  }
  return parseSearchQuery([query, ...extra].join(" "));
}
