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
