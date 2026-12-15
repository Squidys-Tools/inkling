// Puts the stylesheet inside each prerendered page, so a first visit paints as soon as its HTML
// arrives. Each page carries only the rules its own markup and scripts can use; src/allStyles.ts
// fetches the whole sheet, under a hashed name, before the router shows another page.
import { createHash } from "node:crypto";
import { readdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const client = fileURLToPath(new URL("./dist/client/", import.meta.url));
// What `__root.tsx` renders on the server; the browser never renders it (see there).
const link = '<link rel="stylesheet" href="/assets/stylex.css" data-precedence="default"/>';

type Block = { prelude: string; body: string | null };

// Splits CSS into its top-level statements and blocks, stepping over strings and comments.
function blocks(css: string): Block[] {
  const out: Block[] = [];
  let start = 0;
  let depth = 0;
  let open = -1;
  for (let i = 0; i < css.length; i++) {
    const char = css[i];
    if (char === '"' || char === "'") {
      const end = css.indexOf(char, i + 1);
      if (end < 0) throw new Error("unclosed string in the stylesheet");
      i = end;
    } else if (char === "/" && css[i + 1] === "*") {
      const end = css.indexOf("*/", i + 2);
      if (end < 0) throw new Error("unclosed comment in the stylesheet");
      i = end + 1;
    } else if (char === "{") {
      if (depth++ === 0) open = i;
    } else if (char === "}") {
      if (--depth < 0) throw new Error("unbalanced braces in the stylesheet");
      if (depth === 0) {
        out.push({ prelude: css.slice(start, open).trim(), body: css.slice(open + 1, i) });
        start = i + 1;
      }
    } else if (char === ";" && depth === 0) {
      out.push({ prelude: css.slice(start, i).trim(), body: null });
      start = i + 1;
    }
  }
  if (depth !== 0) throw new Error("unbalanced braces in the stylesheet");
  if (css.slice(start).trim()) throw new Error("the stylesheet ends mid-rule");
  return out;
}

// The selectors of a list, split at the commas outside brackets.
function selectors(list: string) {
  const out: string[] = [];
  let depth = 0;
  let start = 0;
  for (let i = 0; i < list.length; i++) {
    if (list[i] === "(" || list[i] === "[") depth++;
    else if (list[i] === ")" || list[i] === "]") depth--;
    else if (list[i] === "," && depth === 0) {
      out.push(list.slice(start, i));
      start = i + 1;
    }
  }
  out.push(list.slice(start));
  return out;
}

// Drops the indents StyleX writes for reading. Strings keep their spaces.
export function tidy(css: string) {
  return css
    .split(/("[^"]*"|'[^']*')/u)
    .map((part, i) => (i % 2 ? part : part.replace(/\s+/gu, " ").replace(/ ?([{};]) ?/gu, "$1")))
    .join("")
    .trim();
}

// Keeps the rules that can match something, given which class names are in use: a selector that
// needs a class nothing uses matches nothing. Other at-rules (keyframes, @property, @font-face)
// stay whole. A layer stays even when empty, since the order layers first appear in sets their
// priority, and the whole sheet may arrive after this one.
export function prune(css: string, used: (name: string) => boolean): string {
  return blocks(css)
    .map(({ prelude, body }) => {
      if (body === null) return `${prelude};`;
      if (/^@(media|supports|container|layer)\b/u.test(prelude)) {
        const inner = prune(body, used);
        return inner || prelude.startsWith("@layer") ? `${prelude}{${inner}}` : "";
      }
      if (prelude.startsWith("@")) return `${prelude}{${body}}`;
      const live = selectors(prelude).some((selector) =>
        [...selector.matchAll(/\.(-?[_a-zA-Z][\w-]*)/gu)].every(([, name]) => used(name!)),
      );
      return live ? `${prelude}{${body}}` : "";
    })
    .join("");
}

// The text of the scripts a page runs: those it names, and what they import up front.
// `import("./x.js")` is the router reaching for another page, which waits on the whole sheet.
async function scripts(html: string) {
  const found = new Set(
    [...html.matchAll(/(?:src|href)="\/assets\/([\w-]+\.js)"/gu)].map(([, file]) => file!),
  );
  const texts: string[] = [];
  for (const file of found) {
    const text = await readFile(join(client, "assets", file), "utf8");
    texts.push(text);
    for (const [, next] of text.matchAll(/(?:from|import)\s*"\.\/([\w-]+\.js)"/gu))
      found.add(next!);
  }
  return texts.join("\n");
}

// Swaps the page's one stylesheet link for `head` (its rules), at the end of the head so the
// browser has found the page's fonts, scripts and pictures before it stops to read the rules.
export function inline(html: string, head: string) {
  const at = html.indexOf(link);
  const end = html.indexOf("</head>");
  if (at < 0 || html.indexOf(link, at + 1) >= 0 || end < at) return null;
  return `${html.slice(0, at)}${html.slice(at + link.length, end)}${head}${html.slice(end)}`;
}

async function pages(dir: string): Promise<string[]> {
  const entries = await readdir(dir, { withFileTypes: true });
  const found = await Promise.all(
    entries.map((entry) => {
      const path = join(dir, entry.name);
      // The demo is its own app with its own stylesheet; media holds static stories.
      if (entry.isDirectory()) return ["demo", "media"].includes(entry.name) ? [] : pages(path);
      return entry.name.endsWith(".html") ? [path] : [];
    }),
  );
  return found.flat();
}

if (import.meta.main) {
  const css = tidy(await readFile(join(client, "assets/stylex.css"), "utf8"));
  if (css.includes("</style")) throw new Error("stylex.css can't be put inside a <style> tag");
  // Eight characters, so vercel.json's rule for hashed assets caches it for good.
  const hash = createHash("sha256").update(css).digest("base64url").slice(0, 8);
  const whole = `/assets/stylex-${hash}.css`;
  await writeFile(join(client, whole), css);
  const files = await pages(client);
  let share = 0;
  for (const file of files) {
    const html = await readFile(file, "utf8");
    const text = `${html}\n${await scripts(html)}`;
    const own = prune(css, (name) => text.includes(name));
    share += own.length / css.length / files.length;
    // src/allStyles.ts reads the meta.
    const head = `<meta name="inkling-styles" content="${whole}"/><style>${own}</style>`;
    const next = inline(html, head);
    if (next === null) throw new Error(`${file} has no single stylesheet link to inline`);
    await writeFile(file, next);
  }
  console.log(
    `[inline-styles] put ${Math.round(share * 100)}% of the stylesheet, on average, in ${files.length} pages`,
  );
}
