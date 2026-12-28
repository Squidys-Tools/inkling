import { expect, test } from "bun:test";
import { parseAppearance, resolveTheme } from "./appearanceModel.ts";

test("an old view toggle or sidebar style is dropped and chooses nothing", () => {
  const actual = parseAppearance(
    JSON.stringify({ sidebarStyle: "classic", viewToggle: "segmented", sidebarToggle: "edge" }),
  );
  expect(actual).toEqual({
    theme: "dark",
    contrast: "system",
    sidebar: "cover",
    cardSize: "medium",
    windowControlsAtRest: "hover",
  });
  expect(actual).not.toHaveProperty("viewToggle");
  expect(actual).not.toHaveProperty("sidebarStyle");
  expect(actual).not.toHaveProperty("sidebarToggle");
  expect(parseAppearance('{"windowControls":"inset"}')).not.toHaveProperty("windowControls");
});

test("invalid or missing Appearance settings use known defaults", () => {
  for (const raw of [
    null,
    "not json",
    "null",
    "[]",
    '{"cardSize":"huge"}',
    '{"gridColumns":"oops"}',
  ])
    expect(parseAppearance(raw)).toEqual({
      theme: "dark",
      contrast: "system",
      sidebar: "cover",
      cardSize: "medium",
      windowControlsAtRest: "hover",
    });
});

test("Strip is the sidebar only when chosen, and an old Shelf choice becomes Strip", () => {
  expect(parseAppearance('{"sidebar":"strip"}').sidebar).toBe("strip");
  expect(parseAppearance('{"sidebar":"shelf"}').sidebar).toBe("strip");
  expect(parseAppearance('{"sidebar":"refined"}').sidebar).toBe("cover");
  expect(parseAppearance('{"sidebar":"classic"}').sidebar).toBe("cover");
});

test("the pill stays hidden at rest unless Always is chosen", () => {
  expect(parseAppearance('{"windowControlsAtRest":"always"}').windowControlsAtRest).toBe("always");
  expect(parseAppearance('{"windowControlsAtRest":"sometimes"}').windowControlsAtRest).toBe(
    "hover",
  );
});

test("the grid keeps the chosen card size, and Medium for anything else", () => {
  expect(parseAppearance('{"cardSize":"large"}').cardSize).toBe("large");
  for (const raw of ['{"cardSize":"huge"}', '{"cardSize":2}'])
    expect(parseAppearance(raw).cardSize).toBe("medium");
});

test("an old column count becomes the card size nearest it, and a chosen size wins", () => {
  for (const [columns, size] of [
    ["3", "large"],
    ["4", "medium"],
    ["5", "small"],
    ["6", "small"],
    ["12", "medium"],
  ] as const)
    expect(parseAppearance(JSON.stringify({ gridColumns: columns })).cardSize).toBe(size);
  expect(parseAppearance('{"gridColumns":5}').cardSize).toBe("medium");
  expect(parseAppearance('{"gridColumns":"3","cardSize":"small"}').cardSize).toBe("small");
  expect(parseAppearance('{"gridColumns":"3"}')).not.toHaveProperty("gridColumns");
});

test("the theme and contrast keep a known choice, and default to dark and the system's", () => {
  expect(parseAppearance('{"theme":"light","contrast":"high"}')).toMatchObject({
    theme: "light",
    contrast: "high",
  });
  for (const raw of ['{"theme":"sepia","contrast":true}', '{"theme":1,"contrast":"more"}'])
    expect(parseAppearance(raw)).toMatchObject({ theme: "dark", contrast: "system" });
  expect(parseAppearance('{"theme":"system"}').theme).toBe("system");
});

test("System takes the system's scheme and contrast, and a choice overrides either", () => {
  const darkMore = { dark: true, moreContrast: true };
  const lightLess = { dark: false, moreContrast: false };
  expect(resolveTheme({ theme: "system", contrast: "system" }, darkMore)).toEqual({
    scheme: "dark",
    highContrast: true,
  });
  expect(resolveTheme({ theme: "system", contrast: "system" }, lightLess)).toEqual({
    scheme: "light",
    highContrast: false,
  });
  expect(resolveTheme({ theme: "light", contrast: "standard" }, darkMore)).toEqual({
    scheme: "light",
    highContrast: false,
  });
  expect(resolveTheme({ theme: "dark", contrast: "high" }, lightLess)).toEqual({
    scheme: "dark",
    highContrast: true,
  });
});
