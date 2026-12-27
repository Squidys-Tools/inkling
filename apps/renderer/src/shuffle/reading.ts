const sameWords = (left: string, right: string) =>
  left.replace(/\s+/gu, " ").trim().toLowerCase() ===
  right.replace(/\s+/gu, " ").trim().toLowerCase();

// Markdown's markers, not its words: headings, quotes, list bullets and todo boxes, emphasis,
// code ticks, images and link targets.
function plainLine(line: string) {
  return line
    .replace(/^\s*(#{1,6}\s+|>\s?|[-*+]\s+(\[[ xX]\]\s+)?|\d+[.)]\s+)/u, "")
    .replace(/!\[[^\]]*\]\([^)]*\)/gu, "")
    .replace(/\[([^\]]*)\]\([^)]*\)/gu, "$1")
    .replace(/\*\*|__|`/gu, "")
    .replace(/(^|\W)[*_](\S(?:.*?\S)?)[*_](?=\W|$)/gu, "$1$2")
    .replace(/\s+/gu, " ")
    .trim();
}

/**
 * A note's or article's words as plain paragraphs for Shuffle's reading surface: no
 * leading copy of the title, which the footer shows, and only as much as fits a glance.
 */
export function readingParagraphs(title: string, text: string, limit = 1600) {
  const lines = text.split("\n").map(plainLine).filter(Boolean);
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
