import { markdownToPlainText } from "inkling-library-core/web/markdown-text";

/** A to-do's `done` is true or false; a plain list item has none. */
type ReadingItem = { text: string; done?: boolean };
type TextBlock =
  | { kind: "heading"; text: string }
  | { kind: "paragraph"; text: string }
  | { kind: "quote"; text: string }
  | { kind: "code"; text: string };
export type ReadingBlock = TextBlock | { kind: "list"; start?: number; items: ReadingItem[] };

const fence = /^\s{0,3}(```|~~~)/u;
const heading = /^\s{0,3}#{1,6}\s+(.*)$/u;
const todo = /^\s*[-*+]\s+\[([ xX])\]\s+(.*)$/u;
const bullet = /^\s*[-*+]\s+(.*)$/u;
const numbered = /^\s*(\d{1,9})[.)]\s+(.*)$/u;
const quote = /^\s*>\s?(.*)$/u;
const rule = /^\s{0,3}([-*_])(\s*\1){2,}\s*$/u;

const sameWords = (left: string, right: string) =>
  left.replace(/\s+/gu, " ").trim().toLowerCase() ===
  right.replace(/\s+/gu, " ").trim().toLowerCase();

function markdownBlocks(markdown: string) {
  const blocks: ReadingBlock[] = [];
  let code: string[] | null = null;
  let list: Extract<ReadingBlock, { kind: "list" }> | null = null;
  const add = (block: TextBlock) => {
    list = null;
    if (block.kind === "code" || block.text) blocks.push(block);
  };
  const addItem = (item: ReadingItem, start?: number) => {
    if (!item.text) return;
    if (!list || (list.start === undefined) !== (start === undefined)) {
      list = { kind: "list", start, items: [] };
      blocks.push(list);
    }
    list.items.push(item);
  };
  for (const line of markdown.split(/\r?\n/u)) {
    if (code) {
      if (fence.test(line)) {
        add({ kind: "code", text: code.join("\n") });
        code = null;
      } else code.push(line);
      continue;
    }
    // A blank line keeps a list going; Markdown's loose lists put one between items.
    if (!line.trim() || rule.test(line)) continue;
    let match: RegExpExecArray | null;
    if (fence.test(line)) code = [];
    else if ((match = heading.exec(line)))
      add({ kind: "heading", text: markdownToPlainText(match[1]) });
    else if ((match = todo.exec(line)))
      addItem({ text: markdownToPlainText(match[2]), done: match[1] !== " " });
    else if ((match = bullet.exec(line))) addItem({ text: markdownToPlainText(match[1]) });
    else if ((match = numbered.exec(line)))
      addItem({ text: markdownToPlainText(match[2]) }, Number(match[1]));
    else if ((match = quote.exec(line)))
      add({ kind: "quote", text: markdownToPlainText(match[1]) });
    else add({ kind: "paragraph", text: markdownToPlainText(line) });
  }
  if (code) add({ kind: "code", text: code.join("\n") });
  return blocks;
}

const plainBlocks = (text: string): ReadingBlock[] =>
  text
    .split(/\r?\n/u)
    .map((line) => line.replace(/\s+/gu, " ").trim())
    .filter(Boolean)
    .map((line) => ({ kind: "paragraph", text: line }));

/**
 * An item's words as blocks for the stage, for display only: Markdown keeps its headings, lists,
 * to-dos, quotes and code but loses its markers; plain text keeps every character. A leading copy
 * of the title is dropped, and the words stop at `limit` characters with `truncated` set.
 */
export function readingBlocks(
  title: string,
  text: string,
  { markdown = false, limit = 4000 }: { markdown?: boolean; limit?: number } = {},
) {
  // A saved page's text can run to a book's length; the stage shows its first pages.
  const head = text.slice(0, limit * 4);
  const parsed = markdown ? markdownBlocks(head) : plainBlocks(head);
  const first = parsed[0];
  if (first && first.kind !== "list" && sameWords(first.text, title)) parsed.shift();

  let left = limit;
  let truncated = text.length > head.length;
  const take = (words: string) => {
    const cut = words.slice(0, left);
    // A cut ends on a whole word where there is one to end on.
    const kept = words.length > left ? `${cut.replace(/\s+\S*$/u, "") || cut.trimEnd()}…` : words;
    if (words.length > left) truncated = true;
    left -= Math.min(words.length, left);
    return kept;
  };
  const blocks: ReadingBlock[] = [];
  for (const block of parsed) {
    if (left <= 0) {
      truncated = true;
      break;
    }
    if (block.kind !== "list") {
      blocks.push({ ...block, text: take(block.text) });
      continue;
    }
    const items: ReadingItem[] = [];
    for (const item of block.items) {
      if (left <= 0) {
        truncated = true;
        break;
      }
      items.push({ ...item, text: take(item.text) });
    }
    blocks.push({ ...block, items });
  }
  return { blocks, truncated };
}
