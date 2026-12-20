import { expect, mock, test } from "bun:test";
import { readThemeSource, themeSourceOf, windowBackgrounds, windowChrome } from "./chrome.ts";

test("Linux and Windows use custom caption buttons without a duplicate native overlay", () => {
  for (const platform of ["linux", "win32"] as const) {
    const { chrome, options } = windowChrome(platform);
    expect(chrome).toEqual({ controls: "custom-right", titlebarHeight: 32, controlsInset: 138 });
    expect(options.frame).toBe(false);
    expect(options.titleBarOverlay).toBeUndefined();
  }
});

test("macOS keeps its existing native traffic lights", () => {
  const { chrome, options } = windowChrome("darwin");
  expect(chrome.controls).toBe("native-left");
  expect(options).toEqual({ titleBarStyle: "hidden", trafficLightPosition: { x: 12, y: 10 } });
});

test("the stored theme is read back, and anything unknown or unreadable is dark, the default", () => {
  expect(readThemeSource('{"theme":"light"}')).toBe("light");
  expect(readThemeSource('{"theme":"dark"}')).toBe("dark");
  expect(readThemeSource('{"theme":"system"}')).toBe("system");
  for (const text of [null, "", "not json", "null", "[]", '{"theme":"sepia"}', '"light"'])
    expect(readThemeSource(text)).toBe("dark");
  expect(themeSourceOf("high")).toBe("dark");
});

test("the ground painted before the first frame is each scheme's color.window", async () => {
  // StyleX compiles these calls away; here they hand back the values.
  mock.module("@stylexjs/stylex", () => ({
    defineVars: (values: object) => values,
    defineConsts: (values: object) => values,
    createTheme: (vars: object, overrides: object) => ({ vars, overrides }),
  }));
  const { color } = await import("@inkling/ui/tokens.stylex");
  const { contrastThemes, schemeThemes } = await import("@inkling/ui/themes");
  const windowOf = (layers: readonly unknown[]) =>
    (layers as { vars: object; overrides: { window?: string } }[])
      .filter((layer) => layer.vars === color)
      .reduce<string>((window, layer) => layer.overrides.window ?? window, String(color.window));
  for (const scheme of ["dark", "light"] as const) {
    expect(windowOf(schemeThemes[scheme])).toBe(windowBackgrounds[scheme]);
    expect(windowOf([...schemeThemes[scheme], ...contrastThemes[scheme]])).toBe(
      windowBackgrounds[scheme],
    );
  }
});
