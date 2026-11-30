import { normalizeHttpUrl, normalizeText, uniqueStrings } from "./url.ts";

/** What a saved book page or EPUB says about the book, beyond an article's fields. */
export interface BookInfo {
  /** ISBN-13, checksum verified. */
  isbn?: string;
  /** Cover candidates from the page itself, best first. */
  coverUrls: string[];
  /** Printed page count, or an estimate from an EPUB's text; it sets the drawn book's thickness. */
  pages?: number;
}

/** A page count as a whole number in a believable range; otherwise null. */
export function normalizePages(value: unknown): number | null {
  const count = typeof value === "number" ? value : Number.parseInt(String(value ?? ""), 10);
  return Number.isFinite(count) && count >= 1 && count <= 20_000 ? Math.round(count) : null;
}

const digits = (value: string) => [...value].map((char) => (char === "X" ? 10 : Number(char)));

function validIsbn10(value: string) {
  const sum = digits(value).reduce((total, digit, index) => total + digit * (10 - index), 0);
  return sum % 11 === 0;
}

function isbn13CheckDigit(first12: string) {
  const sum = digits(first12).reduce(
    (total, digit, index) => total + digit * (index % 2 ? 3 : 1),
    0,
  );
  return String((10 - (sum % 10)) % 10);
}

/** An ISBN-10 or ISBN-13 in any common spelling, as a verified ISBN-13; otherwise null. */
export function normalizeIsbn(value: unknown): string | null {
  if (typeof value !== "string" && typeof value !== "number") return null;
  const cleaned = String(value)
    .toUpperCase()
    .replace(/^\s*(?:URN:)?ISBN(?:-1[03])?:?/u, "")
    .replace(/[\s-]/gu, "");
  if (/^\d{9}[\dX]$/u.test(cleaned)) {
    if (!validIsbn10(cleaned)) return null;
    const first12 = `978${cleaned.slice(0, 9)}`;
    return first12 + isbn13CheckDigit(first12);
  }
  if (/^97[89]\d{10}$/u.test(cleaned))
    return isbn13CheckDigit(cleaned.slice(0, 12)) === cleaned[12] ? cleaned : null;
  return null;
}

/** Open Library's cover for an ISBN; `default=false` makes a missing cover a 404, not a blank. */
export const openLibraryCoverUrl = (isbn: string) =>
  `https://covers.openlibrary.org/b/isbn/${isbn}-L.jpg?default=false`;

const AMAZON_HOST =
  /^(?:www\.|smile\.)?amazon\.(?:com|ca|com\.au|com\.br|com\.mx|co\.uk|co\.jp|de|fr|it|es|nl|se|pl|in|sg|ae|sa|com\.tr|com\.be)$/u;

export type BookLink = { isbn?: string; title?: string };

function slugTitle(slug: string | undefined) {
  if (!slug) return undefined;
  let decoded = slug;
  try {
    decoded = decodeURIComponent(slug);
  } catch {
    // An undecodable slug is used as it is.
  }
  const title = normalizeText(decoded.replace(/[-_]+/gu, " "));
  return title || undefined;
}

/**
 * Links that are a book's own page on a book site. Amazon pages count only when the product
 * id is an ISBN-10, which is how Amazon names print books; a Kindle id says nothing.
 */
export function bookLinkFromUrl(input: string): BookLink | null {
  let url: URL;
  try {
    url = new URL(input);
  } catch {
    return null;
  }
  if (url.protocol !== "https:" && url.protocol !== "http:") return null;
  const host = url.hostname.toLowerCase();
  const segments = url.pathname.split("/").filter(Boolean);
  const at = (name: string) => segments.indexOf(name);

  if (host === "goodreads.com" || host === "www.goodreads.com") {
    const show = at("show");
    return show > 0 && segments[show - 1] === "book" && segments[show + 1] ? {} : null;
  }
  if (host === "openlibrary.org" || host === "www.openlibrary.org") {
    if (segments[0] === "isbn" && segments[1]) {
      const isbn = normalizeIsbn(segments[1]);
      return isbn ? { isbn } : null;
    }
    return (segments[0] === "works" || segments[0] === "books") && segments[1] ? {} : null;
  }
  if (host === "app.thestorygraph.com") return segments[0] === "books" && segments[1] ? {} : null;
  if (host === "bookshop.org" || host === "uk.bookshop.org" || host === "www.bookshop.org") {
    const isbn = normalizeIsbn(url.searchParams.get("ean")) ?? normalizeIsbn(segments.at(-1) ?? "");
    const bookPath =
      (segments[0] === "p" && segments[1] === "books") ||
      segments[0] === "books" ||
      segments[0] === "book" ||
      (segments[0] === "a" && Boolean(isbn));
    if (!bookPath) return null;
    return isbn ? { isbn } : {};
  }
  if (AMAZON_HOST.test(host)) {
    const dp = at("dp");
    const product = at("product");
    const index = dp >= 0 ? dp : product > 0 && segments[product - 1] === "gp" ? product : -1;
    const asin = index >= 0 ? segments[index + 1] : undefined;
    // An ASIN of ten digits is the print book's ISBN-10; letters mean any other product.
    const isbn = asin && /^\d{9}[\dX]$/iu.test(asin) ? normalizeIsbn(asin) : null;
    if (!isbn) return null;
    return { isbn, title: dp > 0 ? slugTitle(segments[dp - 1]) : undefined };
  }
  return null;
}

const typeNames = (type: unknown) =>
  (Array.isArray(type) ? type : [type])
    .filter((value): value is string => typeof value === "string")
    .map((value) => value.split("/").filter(Boolean).pop() ?? value);

const text = (value: unknown) => (typeof value === "string" ? value : "");

function names(value: unknown): string[] {
  if (typeof value === "string") return [value];
  if (Array.isArray(value)) return value.flatMap(names);
  if (value && typeof value === "object") return [text((value as Record<string, unknown>).name)];
  return [];
}

function imageUrls(value: unknown, pageUrl: string): string[] {
  if (typeof value === "string") {
    const url = normalizeHttpUrl(value, pageUrl);
    return url ? [url] : [];
  }
  if (Array.isArray(value)) return value.flatMap((entry) => imageUrls(entry, pageUrl));
  if (value && typeof value === "object") {
    const record = value as Record<string, unknown>;
    return imageUrls(record.url ?? record.contentUrl, pageUrl);
  }
  return [];
}

type JsonLdBook = {
  title: string;
  author: string;
  isbn: string | null;
  pages: number | null;
  covers: string[];
};

function jsonLdBook(node: Record<string, unknown>, pageUrl: string): JsonLdBook | null {
  if (!typeNames(node["@type"]).includes("Book")) return null;
  const editions = Array.isArray(node.workExample) ? node.workExample : [node.workExample];
  const fromEditions = <T>(read: (edition: Record<string, unknown>) => T | null) =>
    editions
      .map((edition) =>
        edition && typeof edition === "object" ? read(edition as Record<string, unknown>) : null,
      )
      .find((value) => value !== null) ?? null;
  const isbn = normalizeIsbn(node.isbn) ?? fromEditions((edition) => normalizeIsbn(edition.isbn));
  const pages =
    normalizePages(node.numberOfPages) ??
    fromEditions((edition) => normalizePages(edition.numberOfPages));
  return {
    title: normalizeText(text(node.name)),
    author: uniqueStrings(names(node.author).map((name) => normalizeText(name))).join(", "),
    isbn,
    pages,
    covers: imageUrls(node.image, pageUrl),
  };
}

function findJsonLdBook(document: Document, pageUrl: string): JsonLdBook | null {
  const visit = (value: unknown, depth: number): JsonLdBook | null => {
    if (depth > 20 || !value || typeof value !== "object") return null;
    if (Array.isArray(value)) {
      for (const entry of value) {
        const found = visit(entry, depth + 1);
        if (found) return found;
      }
      return null;
    }
    const record = value as Record<string, unknown>;
    return (
      jsonLdBook(record, pageUrl) ??
      visit(record["@graph"], depth + 1) ??
      visit(record.mainEntity, depth + 1) ??
      visit(record.mainEntityOfPage, depth + 1)
    );
  };
  for (const script of document.querySelectorAll('script[type="application/ld+json"]')) {
    try {
      const found = visit(JSON.parse(script.textContent ?? ""), 0);
      if (found) return found;
    } catch {
      // A broken block is skipped; others on the page may still describe the book.
    }
  }
  return null;
}

function meta(document: Document, names: string[]) {
  for (const name of names) {
    const element =
      document.querySelector(`meta[property="${name}"]`) ??
      document.querySelector(`meta[name="${name}"]`);
    const content = normalizeText(element?.getAttribute("content"));
    if (content) return content;
  }
  return "";
}

export type PageBook = { book: BookInfo; title?: string; author?: string };

/**
 * The book a page describes, from its schema.org Book block or Open Graph book tags, or null
 * when the page says it is something else and its URL is not a known book page.
 */
export function bookFromPage(
  document: Document,
  pageUrl: string,
  link: BookLink | null,
): PageBook | null {
  const ld = findJsonLdBook(document, pageUrl);
  const ogType = meta(document, ["og:type"]).toLowerCase();
  if (!ld && !link && ogType !== "books.book" && ogType !== "book") return null;
  const isbn = ld?.isbn ?? normalizeIsbn(meta(document, ["books:isbn", "book:isbn"])) ?? link?.isbn;
  const ogImage = normalizeHttpUrl(meta(document, ["og:image", "og:image:url"]), pageUrl);
  return {
    book: {
      ...(isbn ? { isbn } : {}),
      ...(ld?.pages ? { pages: ld.pages } : {}),
      coverUrls: uniqueStrings([...(ld?.covers ?? []), ...(ogImage ? [ogImage] : [])]),
    },
    title: ld?.title || undefined,
    author: ld?.author || undefined,
  };
}

// The interstitials book sites answer a non-browser with, in place of the page.
const CHALLENGE_TITLE =
  /^(?:human verification|robot check|just a moment|attention required|access denied|are you a (?:human|robot)|security check|captcha)\b/iu;

/** A page that is a bot check standing in for the book page, judged by its title. */
export const isChallengePage = (title: string | undefined) =>
  CHALLENGE_TITLE.test(normalizeText(title));

/** Covers taller than this ratio are book covers; wider pictures are site banners. */
export const isCoverShape = (width: number | null, height: number | null) =>
  Boolean(width && height && height / width >= 1.2);
