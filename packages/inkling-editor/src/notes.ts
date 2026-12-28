export function normalizeNoteBody(value: string): string {
  const normalized = value.replace(/\r\n?/gu, "\n");
  if (normalized.trim() === "") return "";
  // Trim only leading/trailing blank lines outside content so fenced code blocks
  // with internal blank lines or leading indentation stay intact.
  const withoutBlankEdges = normalized
    .replace(/^(?:[ \t]*\n)+/u, "")
    .replace(/(?:\n[ \t]*)+$/u, "");
  return /^[ \t]*(?:```|~~~)/u.test(withoutBlankEdges)
    ? withoutBlankEdges.trimEnd()
    : withoutBlankEdges.trim();
}

// A stored note body repeats the item's title as its first heading, so the
// editor and the card show it once. Every read and write path splits it apart
// the same way, and `titleHeading` is `undefined` when the stored body does not
// open with the title, so a caller never re-attaches a heading it did not find.
function splitNoteBody(markdown: string, title: string) {
  const normalized = markdown.replace(/\r\n?/gu, "\n");
  const firstLineEnd = normalized.indexOf("\n");
  const firstLine = (firstLineEnd === -1 ? normalized : normalized.slice(0, firstLineEnd)).trim();
  const isFence = /^(?:```|~~~)/u.test(firstLine);
  const heading = firstLine.replace(/^#{1,6}\s+/u, "").trim();
  const normalizedTitle = title.trim().toLocaleLowerCase();
  const hasTitleHeading =
    !isFence && normalizedTitle !== "" && heading.toLocaleLowerCase() === normalizedTitle;
  if (!hasTitleHeading) return { titleHeading: undefined, body: normalized };
  const body = firstLineEnd === -1 ? "" : normalized.slice(firstLineEnd).replace(/^\n+/u, "");
  return { titleHeading: firstLine, body };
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
  const { titleHeading } = splitNoteBody(markdown, title);
  return titleHeading === undefined
    ? normalizedBody
    : `${titleHeading}\n\n${normalizedBody}`;
}
