import { expect, mock, test } from "bun:test";

// StyleX compiles these calls away; here they hand back the values, so the palettes can be read.
mock.module("@stylexjs/stylex", () => ({
  defineVars: (values: object) => values,
  defineConsts: (values: object) => values,
  createTheme: (vars: object, overrides: object) => ({ vars, overrides }),
}));
const { color } = await import("./tokens.stylex.ts");
const { contrastThemes, schemeThemes } = await import("./themes.ts");

type Palette = Record<string, string>;
type Override = { vars: object; overrides: Palette };

function paletteOf(scheme: "dark" | "light", highContrast: boolean) {
  const layers = [...schemeThemes[scheme], ...(highContrast ? contrastThemes[scheme] : [])];
  return Object.assign(
    { ...(color as unknown as Palette) },
    ...(layers as unknown as Override[])
      .filter((layer) => layer.vars === color)
      .map((layer) => layer.overrides),
  ) as Palette;
}

const channel = (value: number) => {
  const c = value / 255;
  return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
};
const luminance = (hex: string) => {
  const value = Number.parseInt(hex.slice(1), 16);
  return (
    0.2126 * channel((value >> 16) & 255) +
    0.7152 * channel((value >> 8) & 255) +
    0.0722 * channel(value & 255)
  );
};
const contrast = (a: string, b: string) => {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light! + 0.05) / (dark! + 0.05);
};

const grounds = ["window", "app", "frame", "sunken", "surface", "raised"];
const failures = (palette: Palette, roles: string[], minimum: number) =>
  roles.flatMap((role) =>
    grounds
      .map((ground) => [role, ground, contrast(palette[role]!, palette[ground]!)] as const)
      .filter(([, , ratio]) => ratio < minimum)
      .map(([role, ground, ratio]) => `${role} on ${ground}: ${ratio.toFixed(2)}`),
  );

test("light text passes AA and its copper focus ring 3:1 on every surface", () => {
  const light = paletteOf("light", false);
  expect(
    failures(light, ["ink", "inkStrong", "inkSoft", "muted", "accent", "danger", "success"], 4.5),
  ).toEqual([]);
  expect(failures(light, ["accent", "focusRing"], 3)).toEqual([]);
  expect(contrast(light.onAccent!, light.accent!)).toBeGreaterThanOrEqual(4.5);
});

test("high contrast text passes AAA, and its edges and focus rings 3:1, in both schemes", () => {
  for (const scheme of ["dark", "light"] as const) {
    const palette = paletteOf(scheme, true);
    expect(failures(palette, ["ink", "inkStrong", "inkSoft", "muted"], 7)).toEqual([]);
    expect(failures(palette, ["accent", "danger", "success"], 4.5)).toEqual([]);
    expect(failures(palette, ["accent", "focusRing", "borderStrong"], 3)).toEqual([]);
    expect(contrast(palette.onAccent!, palette.accent!)).toBeGreaterThanOrEqual(4.5);
  }
});

test("the dark palette is the variables' defaults: dark themes override nothing", () => {
  expect(schemeThemes.dark).toEqual([]);
  expect(paletteOf("dark", false)).toEqual(color as unknown as Palette);
});
