import { expect, test } from "bun:test";
import { inline } from "./inlineStyles.ts";

const link = '<link rel="stylesheet" href="/assets/stylex.css" data-precedence="default"/>';

test("swaps the page's one stylesheet link for its rules, in the same place", () => {
  expect(inline(`<head><meta/>${link}<style>a{}</style></head>`, "b{c:d}")).toBe(
    "<head><meta/><style>b{c:d}</style><style>a{}</style></head>",
  );
});

test("refuses a page without the link, or with it twice", () => {
  expect(inline("<head></head>", "b{}")).toBeNull();
  expect(inline(`<head>${link}${link}</head>`, "b{}")).toBeNull();
});
