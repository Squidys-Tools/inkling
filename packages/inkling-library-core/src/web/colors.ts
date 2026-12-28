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

const clampChannel = (channel: number) =>
  Number.isFinite(channel) ? Math.min(255, Math.max(0, channel)) : 0;

const linear = (channel: number) => {
  const value = clampChannel(channel) / 255;
  return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
};

/** Parses a `#rgb` or `#rrggbb` hex string into sRGB channels, or returns null when malformed. */
export function parseHexColor(value: string): [number, number, number] | null {
  const trimmed = value.trim();
  const short = /^#([0-9a-f]{3})$/iu.exec(trimmed);
  if (short) {
    const digits = short[1]!;
    return [
      Number.parseInt(digits[0]! + digits[0]!, 16),
      Number.parseInt(digits[1]! + digits[1]!, 16),
      Number.parseInt(digits[2]! + digits[2]!, 16),
    ];
  }
  const full = /^#([0-9a-f]{6})$/iu.exec(trimmed);
  if (!full) return null;
  const hex = Number.parseInt(full[1]!, 16);
  return [(hex >> 16) & 255, (hex >> 8) & 255, hex & 255];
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

const bare = (token: string) => token.toLowerCase().replace(/[^\p{L}&]/gu, "");

/** The color families a query names, and the rest of its words to search as text:
 *  "light blue car" is blue plus "car", and "red and black" is only colors. */
export function colorQuery(query: string) {
  const tokens = query.split(/\s+/u).filter(Boolean);
  const families = new Set<ColorFamily>();
  const rest: string[] = [];
  tokens.forEach((token, index) => {
    const family = familyOfWord.get(bare(token));
    if (family) return void families.add(family);
    const next = tokens[index + 1];
    if (shades.has(bare(token)) && next && familyOfWord.has(bare(next))) return;
    rest.push(token);
  });
  const words = families.size ? rest.filter((token) => !fillers.has(bare(token))) : rest;
  return { families: [...families], rest: words.join(" ") };
}

/** The families a card's own words name, so a note titled "red car ideas" counts as red. */
export function namedColors(text: string) {
  return new Set(text.split(/\s+/u).flatMap((token) => familyOfWord.get(bare(token)) ?? []));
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
  const score = (card: Card) => {
    const named = namedColors(`${card.title ?? ""} ${card.description ?? ""} ${card.ocrText}`);
    const shown = measured.get(card.id);
    return families.filter((family) => shown?.has(family) || named.has(family)).length;
  };
  return cards
    .map((card) => ({ card, score: score(card) }))
    .sort((left, right) => right.score - left.score)
    .map(({ card }) => card);
}
