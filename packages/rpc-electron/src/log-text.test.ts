import { expect, test } from "bun:test";
import { describeError, describePrintedError, scrub } from "./log-text.ts";

// Each message carries SECRET where a real one repeats something the user keeps.
const leaky = [
  `Unexpected token 'S', "SECRET not"... is not valid JSON`,
  `Unexpected token 'S', "say "SECRET" twice"... is not valid JSON`,
  `Unexpected token in ${`"say "SECRET" `.repeat(2_000)}`,
  String.raw`cannot open C:\Users\a.b\My SECRET notes`,
  `cut off before the closing quote: "SECRET and`,
  `fts5: syntax error near "SECRET"`,
  "could not read «SECRET»",
  "fetch failed for https://SECRET.example/SECRET?q=SECRET",
  "could not load data:text/plain,SECRET",
  "getaddrinfo ENOTFOUND SECRET.example",
  "no answer from SECRET@SECRET.example today",
  String.raw`cannot open C:\Users\SECRET Name\My SECRET.png now`,
  String.raw`cannot open \\server\SECRET share\SECRET`,
  "cannot open /home/SECRET name/SECRET file",
  "cannot open ~/SECRET/SECRET file",
  "SECRET.pdf is damaged",
  "Bearer SECRETSECRETSECRETSECRETSECRET",
];

test.each(leaky)("scrub removes what a message repeats: %.80s", (message) => {
  expect(scrub(message)).not.toContain("SECRET");
});

test("scrub keeps the words that say what went wrong", () => {
  expect(scrub("the worker's channel can't open: timed out after 30s")).toBe(
    "the worker's channel can't open: timed out after 30s",
  );
  expect(scrub(`Cannot read properties of undefined (reading 'x')`)).toBe(
    "Cannot read properties of undefined (reading …)",
  );
});

test("an error with a system code leaves its message out", () => {
  const error = Object.assign(new Error("getaddrinfo ENOTFOUND SECRET"), { code: "ENOTFOUND" });
  const summary = describeError(new TypeError("fetch failed", { cause: error }));
  expect(summary).toMatchObject({
    name: "TypeError",
    message: "fetch failed",
    cause: { name: "Error", code: "ENOTFOUND" },
  });
  expect(JSON.stringify(summary)).not.toContain("SECRET");
});

test("SQLite errors keep their generic meaning, not the search they repeat", () => {
  const sqlite = Object.assign(new Error("no such column: SECRET"), {
    code: "ERR_SQLITE_ERROR",
    errstr: "SQL logic error",
  });
  // The shape of Effect's SqlError.
  const summary = describeError({ _tag: "SqlError", message: "query", reason: { cause: sqlite } });
  expect(summary).toMatchObject({
    name: "SqlError",
    cause: { code: "ERR_SQLITE_ERROR", message: "SQL logic error" },
  });
  expect(JSON.stringify(summary)).not.toContain("SECRET");
});

test("a stack keeps calls and bundle positions, without folders or the message", () => {
  const error = new Error("first line\n    at SECRET (note.js:1:2)");
  error.stack = `Error: ${error.message}
    at open (file:///C:/Users/SECRET/AppData/Local/Programs/inkling/resources/app.asar/dist/desktop/library.mjs:12:34)
    at async Promise.all (index 0)
    at node:internal/process/task_queues:95:5
    at /home/SECRET/notes/My SECRET.md:3:4`;
  expect(describeError(error).stack).toEqual([
    "open library.mjs:12:34",
    "node:internal/process/task_queues:95:5",
  ]);
});

test("a console message keeps its stack", () => {
  expect(
    describePrintedError(
      `Uncaught TypeError: no "SECRET"\n    at Xt (app://inkling/assets/index-a1b2.js:4:5678)`,
    ),
  ).toEqual({
    name: "Error",
    message: "Uncaught TypeError: no …",
    stack: ["Xt index-a1b2.js:4:5678"],
  });
});

test("anything can be thrown", () => {
  expect(describeError(undefined)).toEqual({ name: "undefined" });
  expect(describeError(null)).toEqual({ name: "object" });
  expect(describeError("SECRET.png is damaged")).toEqual({
    name: "Error",
    message: "… is damaged",
  });
});
