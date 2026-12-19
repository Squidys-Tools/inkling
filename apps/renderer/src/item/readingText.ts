import { markdownToPlainText } from "@inkling/ingestion/markdown-text";

const fence = /^\s{0,3}(```|~~~)/u;
const sameWords = (left: string, right: string) =>
  left.replace(/\s+/gu, " ").trim().toLowerCase() ===
  right.replace(/\s+/gu, " ").trim().toLowerCase();

// One block per line, except that a fenced code block stays whole, so its fences match.
function markdownBlocks(markdown: string) {
  const blocks: string[] = [];
  let code: string[] | null = null;
  for (const line of markdown.split(/\r?\n/u)) {
    if (code) {
      code.push(line);
      if (fence.test(line)) {
        blocks.push(code.join("\n"));
        code = null;
      }
    } else if (fence.test(line)) code = [line];
    else blocks.push(line);
  }
  if (code) blocks.push(code.join("\n"));
  return blocks.map(markdownToPlainText);
}

/**
 * An item's words as plain paragraphs for the stage, for display only: Markdown loses its markers
 * as on the card, plain text keeps every character, a leading copy of the title is dropped, and
 * the text stops at `limit` characters, a first page.
 */
export function readingParagraphs(
  title: string,
  text: string,
  { markdown = false, limit = 2000 }: { markdown?: boolean; limit?: number } = {},
) {
  // A saved page's text can run to a book's length; the page shows its first screen.
  const head = text.slice(0, limit * 4);
  const lines = (
    markdown ? markdownBlocks(head) : head.split(/\r?\n/u).map((line) => line.replace(/\s+/gu, " "))
  )
    .map((line) => line.trim())
    .filter(Boolean);
  if (lines[0] && sameWords(lines[0], title)) lines.shift();
  const paragraphs: string[] = [];
  let length = 0;
  for (const line of lines) {
    if (length >= limit) break;
    paragraphs.push(
      line.length > limit - length ? `${line.slice(0, limit - length).trimEnd()}…` : line,
    );
    length += line.length;
  }
  return paragraphs;
}
