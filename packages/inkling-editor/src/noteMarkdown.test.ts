import { describe, expect, test } from "bun:test";
import { Editor } from "@tiptap/core";
import { MarkdownManager } from "@tiptap/markdown";
import { JSDOM } from "jsdom";
import { type NoteClasses, noteChanges, noteExtensions } from "./noteMarkdown.ts";
import { normalizeNoteBody, noteBodyForEditor, noteBodyForStorage } from "./notes.ts";

const manager = new MarkdownManager({ extensions: noteExtensions() });
const roundTrip = (markdown: string) =>
  normalizeNoteBody(manager.serialize(manager.parse(normalizeNoteBody(markdown))));

const research = `# Research Notes: Local-First Search

Notes for the *offline search* design meeting, collected from last week's
reading.

## Key ideas

- **FTS5** is the built-in full-text engine. It handles tokenization,
  ranking, and phrase queries without a server.
- **Background processing** should never block capture.

## Questions to settle

1. Do we index \`metadata\` JSON as a blob, or extract fields into separate
   FTS columns?
2. What is the fallback when FTS5 is unavailable?

## Links

- [SQLite FTS5 docs](https://sqlite.org/fts5.html)

> Search is the new shelf.

\`\`\`
const shelf = "search";
\`\`\``;

const todo = `# Reading room

- [x] Measure the wall for the new shelves
- [x] Order the reading chairs (2x, walnut)
- [ ] Fix the drawer that won't close
  - [ ] Find the right screws

## Notes

- [ ] Confirm chair delivery time`;

describe("note markdown", () => {
  test("an empty note stays empty", () => {
    expect(roundTrip("  \n")).toBe("");
  });

  test.each([
    ["research", research],
    ["todo", todo],
  ])("%s settles after the second save", (_name, source) => {
    // Each of the first two saves re-indents a hard-wrapped list continuation; nothing moves after that.
    const twice = roundTrip(roundTrip(source));
    expect(roundTrip(twice)).toBe(twice);
  });

  test("keeps headings, emphasis, links, lists, code and quotes", () => {
    const saved = roundTrip(research);
    for (const fragment of [
      "# Research Notes: Local-First Search",
      "## Key ideas",
      "**FTS5**",
      "*offline search*",
      "[SQLite FTS5 docs](https://sqlite.org/fts5.html)",
      "1. Do we index `metadata` JSON as a blob",
      "> Search is the new shelf.",
      'const shelf = "search";',
    ])
      expect(saved).toContain(fragment);
  });

  test("keeps every task, its checked state and its nesting", () => {
    const saved = roundTrip(todo);
    expect(saved.split("- [x] ").length - 1).toBe(2);
    expect(saved.split("- [ ] ").length - 1).toBe(3);
    expect(saved).toMatch(/\n\s+- \[ \] Find the right screws/u);
  });

  test("styling classes do not change what is saved", () => {
    const classes: NoteClasses = {
      paragraph: "p",
      heading: "h",
      bulletList: "ul",
      orderedList: "ol",
      listItem: "li",
      taskList: "tl",
      taskItem: "ti",
      taskItemDone: "done",
      blockquote: "q",
      codeBlock: "pre",
      code: "code",
      link: "a",
      horizontalRule: "hr",
    };
    const styled = new MarkdownManager({ extensions: noteExtensions(classes) });
    expect(normalizeNoteBody(styled.serialize(styled.parse(todo)))).toBe(roundTrip(todo));
  });
});

describe("note title heading", () => {
  test("the editor gets the body without the heading that repeats the title", () => {
    expect(noteBodyForEditor("# Groceries\n\nMilk", "Groceries")).toBe("Milk");
    expect(noteBodyForEditor("# Other\n\nMilk", "Groceries")).toBe("# Other\n\nMilk");
  });

  test("saving puts the title heading back only when the stored body had it", () => {
    expect(noteBodyForStorage("# Groceries\n\nMilk", "Groceries", "Milk\nEggs")).toBe(
      "# Groceries\n\nMilk\nEggs",
    );
    expect(noteBodyForStorage("Milk", "Groceries", "Eggs")).toBe("Eggs");
  });

  test("an emptied note saves as empty, not as its title alone", () => {
    expect(noteBodyForStorage("# Groceries\n\nMilk", "Groceries", "  \n")).toBe("");
  });

  test("preserves task list checkboxes and headings across mixed CRLF/LF line endings", () => {
    const crlfNote =
      "# Reading room\r\n\r\n- [x] Measure wall\r\n- [ ] Order chairs\n  - [ ] Confirm walnut\r\n\r\n## Notes\r\n\r\n- [ ] Check delivery";
    const editorBody = noteBodyForEditor(crlfNote, "Reading room");
    expect(editorBody).not.toContain("\r");
    expect(editorBody).toStartWith("- [x] Measure wall\n- [ ] Order chairs");

    const stored = noteBodyForStorage(crlfNote, "Reading room", editorBody.replace("\n", "\r\n"));
    expect(stored).not.toContain("\r");
    expect(stored).toStartWith("# Reading room\n\n- [x] Measure wall");

    const saved = roundTrip(crlfNote);
    expect(saved).toContain("# Reading room");
    expect(saved).toContain("## Notes");
    expect(saved.split("- [x] ").length - 1).toBe(1);
    expect(saved.split("- [ ] ").length - 1).toBe(3);
  });

  test("preserves fenced code blocks containing blank lines in noteBodyForStorage", () => {
    const fencedWithBlanks = [
      "```ts",
      "const first = 1;",
      "",
      "const second = 2;",
      "",
      "export function sum() {",
      "  return first + second;",
      "}",
      "```",
    ].join("\n");
    const storedWithHeading = noteBodyForStorage(
      "# Snippet\n\nold",
      "Snippet",
      "\n" + fencedWithBlanks.replaceAll("\n", "\r\n") + "\n\n",
    );
    expect(storedWithHeading).toBe("# Snippet\n\n" + fencedWithBlanks);
    expect(noteBodyForEditor(storedWithHeading, "Snippet")).toBe(fencedWithBlanks);

    const storedStandalone = noteBodyForStorage(fencedWithBlanks, "```ts", fencedWithBlanks);
    expect(storedStandalone).toBe(fencedWithBlanks);

    const roundTripped = roundTrip(storedWithHeading);
    expect(roundTripped).toContain("const first = 1;\n\nconst second = 2;");
    expect(roundTripped).toContain("return first + second;");
  });
});

describe("note changes", () => {
  test("a note that ends in a quote opens unchanged", async () => {
    const dom = new JSDOM("<div></div>", { pretendToBeVisual: true });
    const globals = {
      window: dom.window,
      document: dom.window.document,
      navigator: dom.window.navigator,
      requestAnimationFrame: (run: () => void) => setTimeout(run, 0),
    };
    const before = Object.keys(globals).map((name) => [
      name,
      Object.getOwnPropertyDescriptor(globalThis, name),
    ]);
    for (const [name, value] of Object.entries(globals))
      Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
    try {
      const changes = noteChanges();
      const reports: boolean[] = [];
      const created = Promise.withResolvers<void>();
      // Autofocus adds a trailing paragraph after the quote, and its update, before `create`.
      const editor = new Editor({
        element: dom.window.document.body,
        extensions: noteExtensions(),
        content: "Start with the Dillard.\n\n> **slowly**",
        contentType: "markdown",
        autofocus: "end",
        onUpdate: (event) => reports.push(changes.update(event).changed),
        onCreate: () => created.resolve(),
      });
      await created.promise;
      expect(reports).toEqual([false]);
      editor.commands.insertContentAt(0, "Then ");
      editor.commands.deleteRange({ from: 1, to: 6 });
      expect(reports).toEqual([false, true, false]);
      editor.destroy();
    } finally {
      for (const [name, descriptor] of before)
        if (descriptor) Object.defineProperty(globalThis, name as string, descriptor);
        else delete (globalThis as Record<string, unknown>)[name as string];
    }
  });
});
