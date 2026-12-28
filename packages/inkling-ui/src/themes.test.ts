import { expect, mock, test } from "bun:test";

// StyleX compiles these calls away; here they hand back the values, so the palettes can be read.
// As StyleX does, a theme sets its whole group, the variables it leaves out to their defaults.
mock.module("@stylexjs/stylex", () => ({
  defineVars: (values: object) => values,
  defineConsts: (values: object) => values,
  createTheme: (vars: object, overrides: object) => ({
    vars,
    overrides: { ...vars, ...overrides },
  }),
}));
const tokens = await import("./tokens.stylex.ts");
const { contrastThemes, schemeThemes } = await import("./themes.ts");

type Palette = Record<string, string>;
type Override = { vars: object; overrides: Palette };
type Scheme = "dark" | "light";

/** A variable group as one theme paints it: the defaults, then the scheme's and contrast's layers. */
function paletteOf(group: object, scheme: Scheme, highContrast: boolean) {
  const layers = [...schemeThemes[scheme], ...(highContrast ? contrastThemes[scheme] : [])];
  return Object.assign(
    { ...(group as Palette) },
    ...(layers as unknown as Override[])
      .filter((layer) => layer.vars === group)
      .map((layer) => layer.overrides),
  ) as Palette;
}

type Rgba = [number, number, number, number];
const parse = (value: string): Rgba => {
  const rgba = /^rgba\(([\d.]+), ([\d.]+), ([\d.]+), ([\d.]+)\)$/.exec(value);
  if (rgba) return [Number(rgba[1]), Number(rgba[2]), Number(rgba[3]), Number(rgba[4])];
  const hex = Number.parseInt(value.slice(1), 16);
  if (!/^#[\da-f]{6}$/i.test(value)) throw new Error(`not a color: ${value}`);
  return [(hex >> 16) & 255, (hex >> 8) & 255, hex & 255, 1];
};
// A translucent color is measured as it looks over its ground.
const over = (top: string, ground: string) => {
  const [r, g, b, a] = parse(top);
  const [R, G, B] = parse(ground);
  return [r * a + R * (1 - a), g * a + G * (1 - a), b * a + B * (1 - a)];
};
const channel = (value: number) => {
  const c = value / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
};
const luminance = ([r, g, b]: number[]) =>
  0.2126 * channel(r!) + 0.7152 * channel(g!) + 0.0722 * channel(b!);
const contrast = (top: string, ground: string) => {
  const [light, dark] = [luminance(over(top, ground)), luminance(over(ground, ground))].sort(
    (x, y) => y - x,
  );
  return (light! + 0.05) / (dark! + 0.05);
};

/** Each pair of roles below `minimum`, as `fg on bg: ratio`, so a failure names what to tune. */
function failures(
  palettes: { fg: Palette; bg: Palette },
  roles: string[],
  grounds: string[],
  minimum: number,
) {
  return roles.flatMap((role) =>
    grounds
      .map((ground) => [role, ground, contrast(palettes.fg[role]!, palettes.bg[ground]!)] as const)
      .filter(([, , ratio]) => ratio < minimum)
      .map(([role, ground, ratio]) => `${role} on ${ground}: ${ratio.toFixed(2)}`),
  );
}

const grounds = ["window", "app", "frame", "sunken", "surface", "raised"];

function themeOf(scheme: Scheme, highContrast: boolean) {
  const app = paletteOf(tokens.color, scheme, highContrast);
  const card = paletteOf(tokens.cardColor, scheme, highContrast);
  const space = paletteOf(tokens.spaceColor, scheme, highContrast);
  const item = paletteOf(tokens.itemColor, scheme, highContrast);
  // Cards draw on their own papers; a quote draws on the app's surface.
  const papers = { ...card, surface: app.surface! };
  return { app, card, space, item, papers };
}

test("light text passes AA and its copper focus ring 3:1 on every surface", () => {
  const { app } = themeOf("light", false);
  const text = ["ink", "inkStrong", "inkSoft", "muted", "faint", "accent", "danger", "success"];
  expect(failures({ fg: app, bg: app }, text, grounds, 4.5)).toEqual([]);
  expect(failures({ fg: app, bg: app }, ["accent", "focusRing"], grounds, 3)).toEqual([]);
  expect(contrast(app.onAccent!, app.accent!)).toBeGreaterThanOrEqual(4.5);
});

test("light cards keep their text at AA on their own paper, and Space marks at 3:1", () => {
  const { app, card, space, papers } = themeOf("light", false);
  const fg = card;
  // Cards of words carry their muted text on their own sheet.
  expect(failures({ fg, bg: papers }, ["articleMuted"], ["words"], 4.5)).toEqual([]);
  expect(failures({ fg, bg: papers }, ["quoteText", "quoteKicker"], ["surface"], 4.5)).toEqual([]);
  expect(failures({ fg: space, bg: app }, Object.keys(space), grounds, 3)).toEqual([]);
});

test("high contrast text passes AAA, and its edges and focus rings 3:1, in both schemes", () => {
  for (const scheme of ["dark", "light"] as const) {
    const { app } = themeOf(scheme, true);
    expect(
      failures({ fg: app, bg: app }, ["ink", "inkStrong", "inkSoft", "muted"], grounds, 7),
    ).toEqual([]);
    expect(failures({ fg: app, bg: app }, ["accent", "danger", "success"], grounds, 4.5)).toEqual(
      [],
    );
    const edges = ["accent", "focusRing", "border", "borderStrong"];
    expect(failures({ fg: app, bg: app }, edges, grounds, 3)).toEqual([]);
    expect(contrast(app.onAccent!, app.accent!)).toBeGreaterThanOrEqual(4.5);
  }
});

test("high contrast reaches the cards, Spaces and reader: small text 7:1, marks 3:1", () => {
  for (const scheme of ["dark", "light"] as const) {
    const { app, card, space, item, papers } = themeOf(scheme, true);
    const fg = card;
    expect(failures({ fg, bg: papers }, ["articleMuted"], ["words"], 7)).toEqual([]);
    expect(failures({ fg, bg: papers }, ["quoteText", "quoteKicker"], ["surface"], 7)).toEqual([]);
    expect(failures({ fg: space, bg: app }, Object.keys(space), grounds, 3)).toEqual([]);
    const reader = ["writingInk", "codeInk", "linkInk", "quoteInk"];
    expect(
      failures({ fg: item, bg: { ...item, frame: app.frame! } }, reader, ["frame", "stage"], 7),
    ).toEqual([]);
  }
});

test("light high contrast starts from light, never from the dark defaults", () => {
  const groups = [tokens.color, tokens.cardColor, tokens.spaceColor, tokens.itemColor];
  const reverted = groups.flatMap((group) => {
    const dark = group as unknown as Palette;
    const light = paletteOf(group, "light", false);
    const lightHigh = paletteOf(group, "light", true);
    return Object.keys(light).filter(
      (key) => light[key] !== dark[key] && lightHigh[key] === dark[key],
    );
  });
  expect(reverted).toEqual([]);
});

test("the dark palette is the variables' defaults: dark themes override nothing", () => {
  expect(schemeThemes.dark).toEqual([]);
  expect(paletteOf(tokens.color, "dark", false)).toEqual(tokens.color as unknown as Palette);
});

test("contrast ratio helper satisfies WCAG boundary identities and translucent compositing", () => {
  expect(contrast("#ffffff", "#000000")).toBeCloseTo(21, 5);
  expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 5);
  expect(contrast("#777777", "#777777")).toBeCloseTo(1, 5);
  expect(contrast("rgba(255, 255, 255, 0)", "#23201c")).toBeCloseTo(1, 5);
  expect(contrast("rgba(255, 255, 255, 1)", "#000000")).toBeCloseTo(21, 5);
  expect(() => contrast("not-a-color", "#000000")).toThrow();
});

test("high contrast edge cases keep faint text, selected borders, glass edges, and caption close readable", () => {
  for (const scheme of ["dark", "light"] as const) {
    const { app, card } = themeOf(scheme, true);
    expect(failures({ fg: app, bg: app }, ["faint"], grounds, 4.5)).toEqual([]);
    expect(failures({ fg: app, bg: app }, ["selectedEdge"], grounds, 3)).toEqual([]);
    expect(contrast(app.onCaptionClose!, app.captionClose!)).toBeGreaterThanOrEqual(4.5);
    expect(contrast(app.glassEdge!, app.glass!)).toBeGreaterThanOrEqual(1.5);
    expect(contrast(card.postRule!, card.postPaper!)).toBeGreaterThanOrEqual(1.5);
  }
});
