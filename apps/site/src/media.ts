import media from "virtual:site-media";

/**
 * A screen no wider than 8:9. A picture that covers a box at least as tall as such a screen is
 * fitted by its height, so its middle `height * 8 / 9` or more is all that shows.
 */
export const portrait = "(max-aspect-ratio: 8/9)";

function find(name: string) {
  const entry = media[name];
  if (!entry) throw new Error(`No picture named ${name} in src/media`);
  return entry;
}

/**
 * The `src`, `srcSet` and `sizes` of an `<img>` showing `name` (a path under src/media without
 * `.webp`). `sizes` is how wide the picture is drawn, in CSS px, at its widest: for a picture that
 * covers its box that is wider than the box when the picture is wider than the box's shape.
 */
export function picture(name: string, sizes: string) {
  const { sources } = find(name);
  return {
    src: sources.at(-1)!.src,
    srcSet: sources.map(({ src, width }) => `${src} ${width}w`).join(", "),
    sizes,
  };
}

/** The `sizes` for `name` covering a box at most `width` by `height` CSS px. */
export function cover(name: string, width: number, height: number) {
  const entry = find(name);
  return `${Math.ceil(Math.max(width, (height * entry.width) / entry.height))}px`;
}

/** The narrowest copy of `name` at least `width` px wide, for code that swaps `src` itself. */
export function pictureAt(name: string, width: number) {
  const { sources } = find(name);
  return (sources.find((source) => source.width >= width) ?? sources.at(-1)!).src;
}

/** The `srcSet` and `sizes` of a `<source>` in a `<picture>`. */
export function pictureSource(name: string, sizes: string) {
  const { srcSet } = picture(name, sizes);
  return { srcSet, sizes };
}

/** The full-size `name`, for a picture drawn at or past its own width on every screen. */
export function original(name: string) {
  return find(name).sources.at(-1)!.src;
}

/** How many times wider than tall `name` is. */
export function aspect(name: string) {
  const { width, height } = find(name);
  return width / height;
}
