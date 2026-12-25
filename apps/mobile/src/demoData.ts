export type DemoItemKind =
  | "article"
  | "image"
  | "note"
  | "quote"
  | "pdf"
  | "video"
  | "post"
  | "book"
  | "file";

export type DemoItem = {
  id: string;
  kind: DemoItemKind;
  title: string;
  excerpt: string;
  source: string;
  date: string;
  detail: string;
  minutes?: number;
  pages?: number;
  duration?: string;
  fileSize?: string;
};

export const demoItems: DemoItem[] = [
  {
    id: "article-quiet-search",
    kind: "article",
    title: "Search is the interface",
    excerpt: "Why a library that finds things well does not need another system of folders.",
    source: "quietlibrary.example",
    date: "Today",
    detail:
      "A piece about retrieval as the main act of a personal library: capture should be immediate, and organization can wait until the moment of need.",
    minutes: 7,
  },
  {
    id: "image-window-study",
    kind: "image",
    title: "Blue window study",
    excerpt: "A saved reference for the card treatment: cool light, dense shadow, one warm edge.",
    source: "Screenshots",
    date: "Today",
    detail:
      "An image item stands on its artwork first. Metadata stays secondary until the user asks for it.",
  },
  {
    id: "quote-remembering",
    kind: "quote",
    title: "Remembering is a design problem",
    excerpt: "The best archive is the one that meets you at the moment you almost forgot.",
    source: "A saved line",
    date: "Yesterday",
    detail:
      "Quotes are small pieces of writing with a strong voice. They should feel like paper and type, not like database rows.",
  },
  {
    id: "pdf-reading-notes",
    kind: "pdf",
    title: "Reader interface notes",
    excerpt: "Twenty-four pages of annotations on legibility, scanning, and calm density.",
    source: "research-papers.example",
    date: "Yesterday",
    detail:
      "A PDF keeps the authority of a document. The cover treatment should make page count and progress legible.",
    pages: 24,
  },
  {
    id: "video-rain-room",
    kind: "video",
    title: "A room in rain",
    excerpt: "Ambient video reference for motion that stays quiet instead of asking for attention.",
    source: "video.example",
    date: "Mon",
    detail:
      "A video card is mostly poster and duration. On mobile it should never feel like a loud social feed.",
    duration: "8:24",
  },
  {
    id: "note-capture-shape",
    kind: "note",
    title: "Capture shape",
    excerpt: "One field first. Let the library decide what it is later.",
    source: "Note",
    date: "Mon",
    detail:
      "Notes are the fastest way to test capture. The mobile version should make writing feel immediate and private.",
  },
  {
    id: "post-composition",
    kind: "post",
    title: "Composition post",
    excerpt: "A saved post about cropping visual references before they become noise.",
    source: "x.com",
    date: "Sun",
    detail:
      "Posts carry a social voice, but inside inkling they should feel clipped out of the feed and owned by the library.",
  },
  {
    id: "book-typography",
    kind: "book",
    title: "A grammar of type",
    excerpt: "A book saved for its chapter on texture, measure, and the pace of reading.",
    source: "Open Library",
    date: "Sun",
    detail:
      "A book is an object. A mobile card can use spine, cloth, and foil sparingly without becoming decorative noise.",
    pages: 312,
  },
  {
    id: "file-reference-pack",
    kind: "file",
    title: "Reference pack",
    excerpt: "A folder-like file item that still needs a quiet, searchable shape.",
    source: "Download",
    date: "Dec 18",
    detail:
      "Files with no richer treatment still need a name, type, size, and enough texture to feel kept rather than dropped.",
    fileSize: "18 MB",
  },
  {
    id: "article-instant-capture",
    kind: "article",
    title: "Capture first, enrich later",
    excerpt: "A product note on why saving must finish before extraction even starts.",
    source: "inkling.example",
    date: "Dec 16",
    detail:
      "The product promise in interface form: the card exists immediately, while intelligence stays quiet in the background.",
    minutes: 4,
  },
];

export function matchesQuery(item: DemoItem, query: string) {
  const needle = query.trim().toLowerCase();
  if (!needle) return true;
  return [item.title, item.excerpt, item.source, item.kind, item.detail]
    .join("\n")
    .toLowerCase()
    .includes(needle);
}
