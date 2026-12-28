// Just the Markdown the legal files use, read once per file.

export type Block =
  | { kind: "paragraph"; text: string; clause?: string }
  | { kind: "letters"; items: { mark: string; text: string }[] }
  | { kind: "bullets"; items: string[] }
  | { kind: "numbers"; items: string[] }
  | { kind: "table"; head: string[]; rows: string[][] }
  | { kind: "quote"; paragraphs: string[] }
  | { kind: "subheading"; text: string; id: string };

export type Section = { id: string; number: string; title: string; blocks: Block[] };

export type ParsedDocument = {
  title: string;
  meta: { label: string; value: string }[];
  sections: Section[];
};

const slugify = (text: string) =>
  text
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");

const cells = (line: string) =>
  line
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((cell) => cell.trim());

const clauseStart = /^(\d+(?:\.\d+)+\.)\s+/;
const letterStart = /^\(([a-z]{1,4})\)\s+/;
const numberStart = /^\d+\.\s+/;

const parsed = new Map<string, ParsedDocument>();

export function parseLegal(source: string): ParsedDocument {
  const known = parsed.get(source);
  if (known) return known;

  const doc: ParsedDocument = { title: "", meta: [], sections: [] };
  const lines = source.replace(/<!--[\s\S]*?-->/g, "").split(/\r?\n/);
  let section: Section | null = null;
  let paragraph: string[] = [];

  const push = (block: Block) => {
    section?.blocks.push(block);
  };
  const flush = () => {
    if (!paragraph.length) return;
    const text = paragraph.join(" ");
    paragraph = [];
    const clause = clauseStart.exec(text);
    if (clause) push({ kind: "paragraph", clause: clause[1], text: text.slice(clause[0].length) });
    else push({ kind: "paragraph", text });
  };

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]!.trimEnd();
    const bare = line.trim();

    if (!bare) {
      flush();
      continue;
    }
    if (bare.startsWith("# ")) {
      flush();
      doc.title = bare.slice(2).trim();
      continue;
    }
    if (bare.startsWith("## ")) {
      flush();
      const heading = bare.slice(3).trim();
      const numbered = /^(\d+)\.\s+(.+)$/.exec(heading);
      section = {
        id: slugify(heading),
        number: numbered ? numbered[1]! : "",
        title: numbered ? numbered[2]! : heading,
        blocks: [],
      };
      doc.sections.push(section);
      continue;
    }
    // Before the first section, the bold label lines are the document's dates.
    if (!section) {
      const meta = /^\*\*(.+?):\*\*\s*(.*)$/.exec(bare);
      if (meta) doc.meta.push({ label: meta[1]!, value: meta[2]! });
      continue;
    }
    if (bare.startsWith("### ")) {
      flush();
      const text = bare.slice(4).trim();
      push({ kind: "subheading", text, id: `${section.id}-${slugify(text)}` });
      continue;
    }
    if (bare.startsWith("|")) {
      flush();
      const rows: string[][] = [];
      for (; i < lines.length && lines[i]!.trim().startsWith("|"); i++) {
        const row = lines[i]!.trim();
        if (/^\|?\s*:?-{3,}/.test(row)) continue;
        rows.push(cells(row));
      }
      i--;
      const [head = [], ...body] = rows;
      push({ kind: "table", head, rows: body });
      continue;
    }
    if (bare.startsWith(">")) {
      flush();
      const paragraphs: string[] = [];
      let current: string[] = [];
      for (; i < lines.length && lines[i]!.trim().startsWith(">"); i++) {
        const text = lines[i]!.trim().replace(/^>\s?/, "");
        if (text) current.push(text);
        else if (current.length) {
          paragraphs.push(current.join(" "));
          current = [];
        }
      }
      if (current.length) paragraphs.push(current.join(" "));
      i--;
      push({ kind: "quote", paragraphs });
      continue;
    }
    if (bare.startsWith("- ")) {
      flush();
      const items: string[] = [];
      for (; i < lines.length && lines[i]!.trim().startsWith("- "); i++) {
        items.push(lines[i]!.trim().slice(2));
      }
      i--;
      push({ kind: "bullets", items });
      continue;
    }
    if (letterStart.test(bare)) {
      flush();
      const items: { mark: string; text: string }[] = [];
      for (; i < lines.length; i++) {
        const match = letterStart.exec(lines[i]!.trim());
        if (!match) break;
        items.push({ mark: `(${match[1]})`, text: lines[i]!.trim().slice(match[0].length) });
      }
      i--;
      push({ kind: "letters", items });
      continue;
    }
    if (numberStart.test(bare) && !clauseStart.test(bare) && !paragraph.length) {
      const items: string[] = [];
      for (; i < lines.length; i++) {
        const row = lines[i]!.trim();
        if (!numberStart.test(row) || clauseStart.test(row)) break;
        items.push(row.replace(numberStart, ""));
      }
      i--;
      push({ kind: "numbers", items });
      continue;
    }
    paragraph.push(bare);
  }
  flush();
  parsed.set(source, doc);
  return doc;
}

/** Inline Markdown: code, bold, italic and links, in that order of precedence. */
export const inlineToken = /(`[^`]+`)|(\*\*.+?\*\*)|(\*[^*\s][^*]*\*)|(\[[^\]]+\]\([^)\s]+\))/g;

export const linkParts = /^\[([^\]]+)\]\(([^)\s]+)\)$/;

/** A link between the documents points at its page here; anything else leaves the site. */
export function resolveLink(href: string) {
  const local = /^([a-z-]+)\.md(#.*)?$/.exec(href);
  if (local) return { href: `/legal/${local[1]}${local[2] ?? ""}`, external: false };
  return { href, external: /^https?:/.test(href) };
}

export const clauseId = (clause: string) =>
  `clause-${clause.replace(/\.$/, "").replaceAll(".", "-")}`;
