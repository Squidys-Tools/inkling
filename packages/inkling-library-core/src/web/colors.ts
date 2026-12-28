// The color families search understands. The worker sorts an image's pixels into
// them, and the library and the web preview read color words in a query with them.

export const COLOR_FAMILIES = [
  "red",
  "orange",
  "yellow",
  "green",
  "teal",
  "blue",
  "purple",
  "pink",
  "brown",
  "black",
  "white",
  "gray",
] as const;
export type ColorFamily = (typeof COLOR_FAMILIES)[number];

/** The share of an image's pixels a family must cover for the image to count as that color. */
export const COLOR_MATCH_COVERAGE = 0.05;

const BARE_STRIP_RE = /[^\p{L}&]/gu;
const WHITESPACE_SPLIT_RE = /\s+/u;

const SRGB_TO_LINEAR_LUT = Float64Array.from({ length: 256 }, (_, channel) => {
  const value = channel / 255;
  return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
});

const clampChannel = (channel: number) =>
  Number.isFinite(channel) ? Math.min(255, Math.max(0, channel)) : 0;

const linear = (channel: number) => {
  const clamped = clampChannel(channel);
  const idx = clamped | 0;
  if (idx === clamped) {
    return SRGB_TO_LINEAR_LUT[idx]!;
  }
  const value = clamped / 255;
  return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
};

function hexNibble(code: number): number {
  if (code >= 0x30 && code <= 0x39) return code - 0x30;
  if (code >= 0x61 && code <= 0x66) return code - 0x57;
  if (code >= 0x41 && code <= 0x46) return code - 0x37;
  return -1;
}

/** Parses a `#rgb` or `#rrggbb` hex string into sRGB channels, or returns null when malformed. */
export function parseHexColor(value: string): [number, number, number] | null {
  const trimmed = value.trim();
  const len = trimmed.length;
  if ((len !== 4 && len !== 7) || trimmed.charCodeAt(0) !== 0x23) {
    return null;
  }
  if (len === 4) {
    const r = hexNibble(trimmed.charCodeAt(1));
    const g = hexNibble(trimmed.charCodeAt(2));
    const b = hexNibble(trimmed.charCodeAt(3));
    if ((r | g | b) < 0) return null;
    return [(r << 4) | r, (g << 4) | g, (b << 4) | b];
  }
  const rHi = hexNibble(trimmed.charCodeAt(1));
  const rLo = hexNibble(trimmed.charCodeAt(2));
  const gHi = hexNibble(trimmed.charCodeAt(3));
  const gLo = hexNibble(trimmed.charCodeAt(4));
  const bHi = hexNibble(trimmed.charCodeAt(5));
  const bLo = hexNibble(trimmed.charCodeAt(6));
  if ((rHi | rLo | gHi | gLo | bHi | bLo) < 0) return null;
  return [(rHi << 4) | rLo, (gHi << 4) | gLo, (bHi << 4) | bLo];
}

/** Classifies a hex color string into its search color family, returning null for malformed hex. */
export function colorFamilyFromHex(value: string): ColorFamily | null {
  const rgb = parseHexColor(value);
  return rgb ? colorFamily(rgb[0], rgb[1], rgb[2]) : null;
}

/** Sorts an sRGB pixel into the family people would name it, by its OKLCh lightness, chroma and hue. */
export function colorFamily(red: number, green: number, blue: number): ColorFamily {
  const r = linear(red);
  const g = linear(green);
  const b = linear(blue);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const lightness = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const x = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const y = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  const chroma = Math.hypot(x, y);
  const hue = ((Math.atan2(y, x) * 180) / Math.PI + 360) % 360;

  if (lightness < 0.22) return "black";
  if (chroma < 0.04) return lightness > 0.9 ? "white" : lightness < 0.35 ? "black" : "gray";
  if (
    hue >= 38 &&
    hue < 100 &&
    ((lightness < 0.55 && chroma < 0.17) || (chroma < 0.08 && lightness < 0.85))
  )
    return "brown";
  if (hue < 15 || hue >= 345) return lightness >= 0.45 ? "pink" : "red";
  if (hue < 20) return lightness > 0.64 ? "pink" : "red";
  if (hue < 38) return "red";
  if (hue < 85) return "orange";
  if (hue < 115) return lightness < 0.65 ? "green" : "yellow";
  if (hue < 165) return "green";
  if (hue < 215) return "teal";
  if (hue < 275) return "blue";
  if (hue < 320) return "purple";
  return lightness < 0.5 ? "purple" : "pink";
}

// Food and material words that only sometimes mean a color (lemon, olive, gold, silver)
// are left out, so a search for them stays a search for the word.
const familyWords: Record<ColorFamily, string[]> = {
  red: ["red", "crimson", "scarlet", "maroon", "burgundy"],
  orange: ["orange"],
  yellow: ["yellow"],
  green: ["green"],
  teal: ["teal", "cyan", "turquoise", "aqua"],
  blue: ["blue", "navy", "azure", "cobalt"],
  purple: ["purple", "violet", "lavender", "lilac", "mauve"],
  pink: ["pink", "magenta", "fuchsia"],
  brown: ["brown", "beige", "khaki"],
  black: ["black"],
  white: ["white"],
  gray: ["gray", "grey"],
};
const familyOfWord = new Map(
  Object.entries(familyWords).flatMap(([family, words]) =>
    words.map((word) => [word, family as ColorFamily] as const),
  ),
);
const shades = new Set(["light", "dark", "bright", "pale", "deep"]);
const fillers = new Set(["and", "or", "&", "the", "a", "an"]);

const bare = (token: string) => token.toLowerCase().replace(BARE_STRIP_RE, "");

/** The color families a query names, and the rest of its words to search as text:
 *  "light blue car" is blue plus "car", and "red and black" is only colors. */
export function colorQuery(query: string) {
  const tokens = query.split(WHITESPACE_SPLIT_RE).filter(Boolean);
  const families = new Set<ColorFamily>();
  const rest: string[] = [];
  for (let index = 0; index < tokens.length; index++) {
    const token = tokens[index]!;
    const cleaned = bare(token);
    const family = familyOfWord.get(cleaned);
    if (family) {
      families.add(family);
      continue;
    }
    const next = tokens[index + 1];
    if (shades.has(cleaned) && next && familyOfWord.has(bare(next))) continue;
    rest.push(token);
  }
  const words = families.size ? rest.filter((token) => !fillers.has(bare(token))) : rest;
  return { families: [...families], rest: words.join(" ") };
}

/** The families a card's own words name, so a note titled "red car ideas" counts as red. */
export function namedColors(text: string) {
  const found = new Set<ColorFamily>();
  if (!text) return found;
  for (const token of text.split(WHITESPACE_SPLIT_RE)) {
    if (!token) continue;
    const family = familyOfWord.get(bare(token));
    if (family) found.add(family);
  }
  return found;
}

type DescribedCard = {
  id: string;
  title: string | null;
  description: string | null;
  ocrText: string;
};

/** Moves cards showing more of the asked-for colors up; the rest keep their order below them.
 *  `measured` holds the families each image covers at least COLOR_MATCH_COVERAGE of. */
export function rankByColor<Card extends DescribedCard>(
  cards: readonly Card[],
  families: readonly ColorFamily[],
  measured: ReadonlyMap<string, ReadonlySet<ColorFamily>>,
) {
  if (families.length === 0) return [...cards];
  const scored = cards.map((card) => {
    const named = namedColors(`${card.title ?? ""} ${card.description ?? ""} ${card.ocrText}`);
    const shown = measured.get(card.id);
    let score = 0;
    for (const family of families) {
      if (shown?.has(family) || named.has(family)) score++;
    }
    return { card, score };
  });
  scored.sort((left, right) => right.score - left.score);
  return scored.map(({ card }) => card);
}
