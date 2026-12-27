import { posix } from "node:path";
import { inflateRawSync } from "node:zlib";
import { normalizeIsbn } from "@inkling/ingestion/book";
import { DOMParser, parseHTML } from "linkedom";

type ZipEntry = { method: number; compressedSize: number; size: number; offset: number };

const MAX_XML_BYTES = 4 * 1024 * 1024;
const MAX_COVER_BYTES = 25 * 1024 * 1024;
// Reading stops here when counting pages; a longer book is drawn at the thickest anyway.
const MAX_TEXT_BYTES = 48 * 1024 * 1024;
// About 300 words of 6 characters: a printed trade paperback's page.
const CHARACTERS_PER_PAGE = 1_800;

/** The central directory of a zip, by entry name. Zip64 archives are refused. */
function zipEntries(zip: Buffer) {
  const floor = Math.max(0, zip.length - 65_557);
  let end = -1;
  for (let at = zip.length - 22; at >= floor; at--) {
    if (zip.readUInt32LE(at) === 0x06054b50) {
      end = at;
      break;
    }
  }
  if (end < 0) throw new Error("not a zip archive");
  const entries = new Map<string, ZipEntry>();
  const count = zip.readUInt16LE(end + 10);
  let at = zip.readUInt32LE(end + 16);
  for (let index = 0; index < count; index++) {
    if (zip.readUInt32LE(at) !== 0x02014b50) throw new Error("damaged zip directory");
    const nameLength = zip.readUInt16LE(at + 28);
    const skip = nameLength + zip.readUInt16LE(at + 30) + zip.readUInt16LE(at + 32);
    entries.set(zip.toString("utf8", at + 46, at + 46 + nameLength), {
      method: zip.readUInt16LE(at + 10),
      compressedSize: zip.readUInt32LE(at + 20),
      size: zip.readUInt32LE(at + 24),
      offset: zip.readUInt32LE(at + 42),
    });
    at += 46 + skip;
  }
  return entries;
}

function readEntry(zip: Buffer, entry: ZipEntry, maxBytes: number) {
  // The declared size is only a hint; the caps on the bytes themselves are what hold.
  if (entry.size > maxBytes) throw new Error("zip entry is too large");
  if (zip.readUInt32LE(entry.offset) !== 0x04034b50) throw new Error("damaged zip entry");
  const start =
    entry.offset + 30 + zip.readUInt16LE(entry.offset + 26) + zip.readUInt16LE(entry.offset + 28);
  const data = zip.subarray(start, start + entry.compressedSize);
  if (entry.method === 0) {
    if (data.length > maxBytes) throw new Error("zip entry is too large");
    return data;
  }
  if (entry.method === 8) return inflateRawSync(data, { maxOutputLength: maxBytes });
  throw new Error(`unsupported zip compression ${entry.method}`);
}

const localName = (element: Element) => element.tagName.toLowerCase().split(":").pop() ?? "";
const elements = (document: Document, name: string) =>
  [...document.querySelectorAll("*")].filter((element) => localName(element) === name);
const textOf = (element: Element | undefined) =>
  (element?.textContent ?? "").replace(/\s+/gu, " ").trim();

function plainText(markup: string) {
  const { document } = parseHTML(`<html><body>${markup}</body></html>`);
  return (document.body.textContent ?? "").replace(/\s+/gu, " ").trim();
}

/** A manifest href resolved against the file that names it, as a zip entry name. */
function entryName(base: string, href: string) {
  let path = href.split("#")[0] ?? "";
  try {
    path = decodeURIComponent(path);
  } catch {
    // An undecodable href is looked up as written.
  }
  return posix.normalize(posix.join(posix.dirname(base), path)).replace(/^\/+/u, "");
}

export type EpubContents = {
  title: string;
  author: string;
  description: string;
  isbn: string | null;
  /** Estimated from the length of the reading order's text. */
  pages: number | null;
  cover: Buffer | null;
};

const markupText = (markup: string) =>
  markup
    .replace(/<(head|style|script)\b[\s\S]*?<\/\1\s*>/giu, " ")
    .replace(/<[^>]*>/gu, " ")
    .replace(/&[#\w]+;/gu, "x")
    .replace(/\s+/gu, " ")
    .trim();

/** The title, authors, description, ISBN and cover image an EPUB's package file names. */
export function readEpubContents(bytes: Buffer): EpubContents {
  const zip = Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const entries = zipEntries(zip);
  const xml = (name: string) => {
    const entry = entries.get(name);
    if (!entry) return null;
    const source = readEntry(zip, entry, MAX_XML_BYTES).toString("utf8");
    return new DOMParser().parseFromString(source, "text/xml") as unknown as Document;
  };

  const container = xml("META-INF/container.xml");
  const opfPath = container && elements(container, "rootfile")[0]?.getAttribute("full-path");
  const opf = opfPath ? xml(opfPath) : null;
  if (!opfPath || !opf) throw new Error("the EPUB has no package file");

  const isbn =
    elements(opf, "identifier")
      .map((element) => normalizeIsbn(textOf(element)))
      .find((value) => value !== null) ?? null;
  const items = elements(opf, "item");
  const isImage = (item: Element) => (item.getAttribute("media-type") ?? "").startsWith("image/");
  const coverId = elements(opf, "meta")
    .find((meta) => meta.getAttribute("name") === "cover")
    ?.getAttribute("content");
  const coverItem =
    items.find((item) =>
      (item.getAttribute("properties") ?? "").split(/\s+/u).includes("cover-image"),
    ) ??
    items.find((item) => coverId && item.getAttribute("id") === coverId && isImage(item)) ??
    items.find(
      (item) =>
        isImage(item) && /cover/iu.test(`${item.getAttribute("id")} ${item.getAttribute("href")}`),
    );

  let coverEntry = coverItem ? entryName(opfPath, coverItem.getAttribute("href") ?? "") : null;
  if (!coverEntry) {
    // EPUB 2 books may only point at a cover page; its first picture is the cover.
    const page = elements(opf, "reference").find((ref) => ref.getAttribute("type") === "cover");
    const pagePath = page && entryName(opfPath, page.getAttribute("href") ?? "");
    const pageEntry = pagePath ? entries.get(pagePath) : undefined;
    if (pagePath && pageEntry) {
      const { document } = parseHTML(readEntry(zip, pageEntry, MAX_XML_BYTES).toString("utf8"));
      const source =
        document.querySelector("img")?.getAttribute("src") ??
        document.querySelector("image")?.getAttribute("xlink:href") ??
        document.querySelector("image")?.getAttribute("href");
      if (source) coverEntry = entryName(pagePath, source);
    }
  }
  const cover = coverEntry ? entries.get(coverEntry) : undefined;

  const hrefs = new Map(items.map((item) => [item.getAttribute("id"), item.getAttribute("href")]));
  let characters = 0;
  let read = 0;
  for (const ref of elements(opf, "itemref")) {
    const href = hrefs.get(ref.getAttribute("idref"));
    const entry = href ? entries.get(entryName(opfPath, href)) : undefined;
    if (!entry || entry.size > MAX_XML_BYTES || read + entry.size > MAX_TEXT_BYTES) continue;
    read += entry.size;
    characters += markupText(readEntry(zip, entry, MAX_XML_BYTES).toString("utf8")).length;
  }

  return {
    title: textOf(elements(opf, "title")[0]),
    author: [...new Set(elements(opf, "creator").map(textOf).filter(Boolean))].join(", "),
    description: plainText(textOf(elements(opf, "description")[0])),
    isbn,
    pages: characters ? Math.max(1, Math.round(characters / CHARACTERS_PER_PAGE)) : null,
    cover: cover ? readEntry(zip, cover, MAX_COVER_BYTES) : null,
  };
}
