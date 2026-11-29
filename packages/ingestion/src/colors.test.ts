import { expect, test } from "bun:test";
import { type ColorFamily, colorFamily, colorQuery, namedColors, rankByColor } from "./colors.ts";

const hex = (value: string) => {
  const n = Number.parseInt(value.slice(1), 16);
  return colorFamily(n >> 16, (n >> 8) & 255, n & 255);
};

test("pixels sort into the color people would name, including dark, light and muted shades", () => {
  const expected = {
    red: ["#ff0000", "#8b0000", "#a52a2a", "#dc143c", "#fa8072", "#800000", "#5c0a1e"],
    pink: ["#ffc0cb", "#ff69b4", "#ff1493", "#ff00ff", "#ee82ee", "#db7093", "#c71585"],
    orange: ["#ff7f50", "#ffa500", "#ff8c00", "#d2691e"],
    yellow: ["#ffff00", "#ffd700", "#f0e68c"],
    green: ["#008000", "#00ff00", "#9acd32", "#2e8b57", "#808000"],
    teal: ["#008080", "#40e0d0", "#00ffff"],
    blue: ["#0000ff", "#000080", "#87ceeb", "#4682b4"],
    purple: ["#800080", "#8a2be2", "#6a5acd"],
    brown: ["#8b4513", "#d2b48c"],
    black: ["#000000", "#111111", "#1a1a2e"],
    white: ["#ffffff", "#f5f5dc", "#e6e6fa"],
    gray: ["#808080", "#c0c0c0", "#2f4f4f"],
  };
  for (const [family, colors] of Object.entries(expected))
    for (const color of colors) expect([color, hex(color)]).toEqual([color, family]);
});

test("a query's color words become families and the other words stay a text search", () => {
  expect(colorQuery("red")).toEqual({ families: ["red"], rest: "" });
  expect(colorQuery("Red car")).toEqual({ families: ["red"], rest: "car" });
  expect(colorQuery("light blue poster")).toEqual({ families: ["blue"], rest: "poster" });
  expect(colorQuery("blue and orange")).toEqual({ families: ["blue", "orange"], rest: "" });
  expect(colorQuery("black & white")).toEqual({ families: ["black", "white"], rest: "" });
  expect(colorQuery("grey, navy")).toEqual({ families: ["gray", "blue"], rest: "" });
  expect(colorQuery("the green")).toEqual({ families: ["green"], rest: "" });
  expect(colorQuery("red and blue cars")).toEqual({ families: ["red", "blue"], rest: "cars" });
  expect(colorQuery("cats and dogs in green")).toEqual({
    families: ["green"],
    rest: "cats dogs in",
  });
  expect(colorQuery("the cats and dogs")).toEqual({ families: [], rest: "the cats and dogs" });
  for (const query of ["dark mode", "lemon tart", "gold ring", "redux notes", ""])
    expect(colorQuery(query)).toEqual({ families: [], rest: query });
});

test("a card's own words can name its colors", () => {
  expect(namedColors("Red car ideas, in grey")).toEqual(new Set(["red", "gray"]));
  expect(namedColors("Redux reducers")).toEqual(new Set());
});

test("cards showing more of the asked-for colors rank higher, and the rest stay below in order", () => {
  const card = (id: string, title = "") => ({ id, title, description: null, ocrText: "" });
  const cards = [
    card("plain"),
    card("blue"),
    card("note", "Red and blue ideas"),
    card("red"),
    card("other"),
  ];
  const measured = new Map<string, ReadonlySet<ColorFamily>>([
    ["blue", new Set(["blue"])],
    ["red", new Set(["red"])],
  ]);
  expect(rankByColor(cards, ["red", "blue"], measured).map(({ id }) => id)).toEqual([
    "note",
    "blue",
    "red",
    "plain",
    "other",
  ]);
  expect(rankByColor(cards, ["red"], measured).map(({ id }) => id)).toEqual([
    "note",
    "red",
    "plain",
    "blue",
    "other",
  ]);
});
