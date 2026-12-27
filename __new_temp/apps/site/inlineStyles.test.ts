import { expect, test } from "bun:test";
import { inline, prune, tidy } from "./inlineStyles.ts";

const link = '<link rel="stylesheet" href="/assets/stylex.css" data-precedence="default"/>';

test("swaps the page's one stylesheet link for its rules, at the end of the head", () => {
  expect(
    inline(`<head><meta/>${link}<link/><style>a{}</style></head><body>`, "<style>b{}</style>"),
  ).toBe("<head><meta/><link/><style>a{}</style><style>b{}</style></head><body>");
});

test("refuses a page without the link, or with it twice", () => {
  expect(inline("<head></head>", "b")).toBeNull();
  expect(inline(`<head>${link}${link}</head>`, "b")).toBeNull();
});

test("keeps the rules whose classes are all in use, in their order", () => {
  const used = (name: string) => ["xa", "xb", "marker"].includes(name);
  const css = tidy(`
    @layer priority1 {
      :root, .xgone { --v: 1px; }
      .xa { color: red; }
      .xgone { color: blue; }
    }
    @layer priority2 {
      .xgone:hover { color: green; }
    }
    @media (min-width: 900px) {
      .xb.xb { margin: 0; }
      .xgone { margin: 1px; }
    }
    @media (max-width: 10px) { .xgone { margin: 2px; } }
    .marker:hover .xa, .xgone .xb { opacity: 0; }
    .marker .xgone { opacity: 1; }
    @keyframes xgone-B { to { opacity: 0; } }
    @property --x-width { syntax: "*"; inherits: false; }
  `);
  expect(prune(css, used)).toBe(
    "@layer priority1{:root, .xgone{--v: 1px;}.xa{color: red;}}" +
      "@layer priority2{}" +
      "@media (min-width: 900px){.xb.xb{margin: 0;}}" +
      ".marker:hover .xa, .xgone .xb{opacity: 0;}" +
      "@keyframes xgone-B{to{opacity: 0;}}" +
      '@property --x-width{syntax: "*";inherits: false;}',
  );
});

test("keeps the spaces inside strings", () => {
  expect(tidy(`a {\n  font-family: "DM  Sans",  serif;\n}`)).toBe(
    `a{font-family: "DM  Sans", serif;}`,
  );
});
