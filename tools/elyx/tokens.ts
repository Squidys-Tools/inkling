// Emits design/tokens/*.elyx from the compiled mirror of tokens.stylex.ts: the
// var(--…) references join against the stylesheet's :root definitions, so values
// are exact and typed once. The files are a read-only projection that regenerates
// on every compile; token edits happen in the source.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

// The marketing palettes stay out: the site has its own surfaces, and the app
// design system is what screens here compose with. Widening the design system's
// scope starts in tokens.stylex.ts, not here.
const FILES: Record<
  string,
  { groups: string[]; lengths?: string[]; strings?: string[]; rename?: Record<string, string> }
> = {
  "design/tokens/colors.elyx": {
    groups: [
      "color",
      "spaceColor",
      "kindColor",
      "bookColor",
      "cardColor",
      "itemColor",
      "mascotColor",
    ],
  },
  "design/tokens/type.elyx": {
    groups: ["font", "text"],
    lengths: ["text"],
    strings: ["font"],
    // `text` is Elyx's built-in text kind: no group can carry the name.
    rename: { text: "textSize" },
  },
  "design/tokens/space.elyx": {
    groups: ["space", "radius", "layout"],
    lengths: ["space", "radius", "layout"],
  },
  "design/tokens/motion.elyx": {
    groups: ["motion"],
    strings: ["motion"],
  },
};

const SKIP_KEYS = new Set(["__varGroupHash__"]);

function toHexAlpha(value: string): string | null {
  const match = value.match(/^rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)(?:\s*[,/]\s*([\d.]+))?\s*\)$/);
  if (!match) return null;
  const [, r, g, b, a] = match;
  const hex = (n: number) => n.toString(16).padStart(2, "0");
  const alpha = a === undefined ? "" : hex(Math.round(Number(a) * 255));
  return `#${hex(Number(r))}${hex(Number(g))}${hex(Number(b))}${alpha}`;
}

function tokenValue(raw: string, kind: "color" | "length" | "string"): string {
  if (kind === "color") {
    const converted = toHexAlpha(raw);
    if (converted) return converted;
    if (/^#[0-9a-fA-F]{3,8}$/.test(raw)) return raw.toLowerCase();
    // Gradients and the like have no color literal: keep them as strings so
    // the token still documents the value.
    return JSON.stringify(raw);
  }
  if (kind === "length" && /^-?[\d.]+(?:px|%)$/.test(raw)) return raw;
  return JSON.stringify(raw);
}

async function extractValues(root: string, mirrorTokens: string, cssPath: string) {
  const mod = (await import(pathToFileURL(join(root, mirrorTokens)).href)) as Record<
    string,
    Record<string, unknown>
  >;
  const css = readFileSync(join(root, cssPath), "utf8");
  const vars: Record<string, string> = {};
  for (const match of css.matchAll(/:root[^{]*\{([^}]*)\}/g)) {
    for (const declaration of match[1].split(";")) {
      const parsed = declaration.match(/(--\w+)\s*:\s*(.+)/);
      // First wins: reduced-motion overrides repeat the definitions inside a
      // media query later in the stylesheet, and the tokens carry the defaults.
      if (parsed && !(parsed[1] in vars)) vars[parsed[1]] = parsed[2].trim();
    }
  }
  const values: Record<string, Record<string, string>> = {};
  for (const [group, entries] of Object.entries(mod)) {
    if (typeof entries !== "object" || entries === null) continue;
    values[group] = {};
    for (const [name, reference] of Object.entries(entries)) {
      if (SKIP_KEYS.has(name) || typeof reference !== "string") continue;
      const variable = reference.match(/^var\((--\w+)\)$/);
      values[group][name] = variable ? (vars[variable[1]] ?? reference) : reference;
    }
  }
  return values;
}

/** Writes the four token files. Returns how many tokens were written. */
export async function emitTokenFiles(root: string, mirrorTokens: string, cssPath: string) {
  const values = await extractValues(root, mirrorTokens, cssPath);
  const { mkdirSync, writeFileSync } = await import("node:fs");
  const { dirname } = await import("node:path");
  let count = 0;
  for (const [file, spec] of Object.entries(FILES)) {
    const parts: string[] = [
      "// Generated from packages/ui/src/tokens.stylex.ts by bun tools/elyx/compile.ts.",
      "// Edit the source, never this file: it is the design system's read-only projection.",
      "",
    ];
    for (const group of spec.groups) {
      const entries = values[group];
      if (!entries) continue;
      const kind = spec.lengths?.includes(group)
        ? ("length" as const)
        : spec.strings?.includes(group)
          ? ("string" as const)
          : ("color" as const);
      const members = Object.entries(entries)
        .map(([name, raw]) => `  ${name}: ${tokenValue(raw, kind)}`)
        .join(",\n");
      parts.push(`export ${spec.rename?.[group] ?? group} = tokens {\n${members}\n}`, "");
    }
    const path = join(root, file);
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, parts.join("\n"));
    count += spec.groups.reduce((sum, group) => sum + Object.keys(values[group] ?? {}).length, 0);
  }
  return count;
}
