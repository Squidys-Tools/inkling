export const ITEM_KINDS = [
  "Article",
  "Image",
  "Note",
  "PDF",
  "Quote",
  "Video",
  "Post",
  "Book",
  "File",
] as const;
export type ItemKind = (typeof ITEM_KINDS)[number];

/** What search can narrow to: each card kind, and screenshots, which are images too. */
export const SEARCH_KINDS = [...ITEM_KINDS, "Screenshot"] as const;
export type SearchKind = (typeof SEARCH_KINDS)[number];
