// Puts the site's one stylesheet inside each prerendered page, so a first visit paints as soon as
// its HTML arrives instead of waiting on a second request. Runs after `vite build`.
import { readdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const client = fileURLToPath(new URL("./dist/client/", import.meta.url));
// What `__root.tsx` renders on the server; the browser never renders it (see there).
const link = '<link rel="stylesheet" href="/assets/stylex.css" data-precedence="default"/>';

export function inline(html: string, css: string) {
  const at = html.indexOf(link);
  if (at < 0 || html.indexOf(link, at + 1) >= 0) return null;
  return `${html.slice(0, at)}<style>${css}</style>${html.slice(at + link.length)}`;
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
  const css = (await readFile(join(client, "assets/stylex.css"), "utf8")).trim();
  if (css.includes("</style")) throw new Error("stylex.css can't be put inside a <style> tag");
  const files = await pages(client);
  for (const file of files) {
    const html = await readFile(file, "utf8");
    const next = inline(html, css);
    if (next === null) throw new Error(`${file} has no single stylesheet link to inline`);
    await writeFile(file, next);
  }
  console.log(`[inline-styles] put stylex.css in ${files.length} pages`);
}
