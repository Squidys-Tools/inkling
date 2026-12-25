import { readFileSync, readdirSync } from "node:fs";
import { join, sep } from "node:path";
import { expect, test } from "bun:test";
import { isControlId, namedControls } from "@inkling/contracts/controls";
import { shortcuts } from "@inkling/contracts/shortcuts";
import {
  devDir,
  mentions,
  pickRun,
} from "../../.claude/skills/verify-inkling/scripts/clean-dev.ts";
import { worktreeApp } from "../repo/clean-worktree.ts";

const electron = (command: string) => ({ pid: 1, name: "electron.exe", command });

const root = join(import.meta.dir, "..", "..");

const filesIn = (directory: string) =>
  readdirSync(directory, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => join(entry.parentPath, entry.name))
    .sort();

type Reference = { name: string; file: string; line: number };

type CodeSpan = { text: string; line: number };

const markdownCodeSpans = (markdown: string) => {
  const spans: CodeSpan[] = [];
  let fence: string | undefined;
  markdown.split("\n").forEach((line, index) => {
    const fenceMark = /^\s*(`{3,}|~{3,})/.exec(line)?.[1];
    if (fence) {
      if (fenceMark?.startsWith(fence[0])) fence = undefined;
      else spans.push({ text: line, line: index + 1 });
      return;
    }
    if (fenceMark) {
      fence = fenceMark;
      return;
    }
    for (const match of line.matchAll(/`([^`\n]+)`/g))
      spans.push({ text: match[1], line: index + 1 });
  });
  return spans;
};

const explicitCommand = /\b(?:\$I\s+)?command\s+([a-z][A-Za-z0-9]*)\b/g;
const objectCommand = /["']?command["']?\s*:\s*["']([a-z][A-Za-z0-9]*)["']/g;
const runCommand = /^\s*run\s+([a-z][A-Za-z0-9]*)\b/g;
const shorthandCommand =
  /(?:^|\s)([a-z][A-Za-z0-9]*)\s+(?=(?:'?(?:to|item|space|id|confirm|control|value|text|key|mod|shift|alt)=))/g;
const controlArgument = /\bcontrol=(?:["']?)([A-Za-z0-9_:.<>-]+)/g;
const dataControlReference = /\bdata-control=["']([^"']+)["']/g;
const spacedControlReference = /\bcontrol\s+([a-z][\w:.-]*)\b/g;

const referencesInCodeSpan = (text: string) => {
  const commands = new Set<string>();
  const controls = new Set<string>();
  for (const pattern of [explicitCommand, objectCommand, runCommand, shorthandCommand])
    for (const match of text.matchAll(pattern)) commands.add(match[1]);
  for (const pattern of [controlArgument, dataControlReference, spacedControlReference])
    for (const match of text.matchAll(pattern)) {
      const name = match[1];
      if (!/^(?:<[^<>]+>)+$/.test(name)) controls.add(name);
    }
  return { commands: [...commands].sort(), controls: [...controls].sort() };
};

const referencesInMarkdown = (markdown: string) => {
  const commands = new Set<string>();
  const controls = new Set<string>();
  for (const span of markdownCodeSpans(markdown)) {
    const found = referencesInCodeSpan(span.text);
    for (const name of found.commands) commands.add(name);
    for (const name of found.controls) controls.add(name);
  }
  return { commands: [...commands].sort(), controls: [...controls].sort() };
};

const featureReferences = () => {
  const featuresDirectory = join(root, ".agents", "skills", "verify-inkling", "features");
  const commands = new Map<string, Reference>();
  const controls = new Map<string, Reference>();
  const add = (map: Map<string, Reference>, name: string, file: string, line: number) => {
    if (!map.has(name)) map.set(name, { name, file, line });
  };
  for (const path of filesIn(featuresDirectory).filter((file) => file.endsWith(".md"))) {
    const file = path.slice(root.length + 1).replaceAll(sep, "/");
    for (const span of markdownCodeSpans(readFileSync(path, "utf8"))) {
      const found = referencesInCodeSpan(span.text);
      for (const name of found.commands) add(commands, name, file, span.line);
      for (const name of found.controls) add(controls, name, file, span.line);
    }
  }
  return { commands: [...commands.values()], controls: [...controls.values()] };
};

const parseActionCommands = () => {
  const source = readFileSync(join(root, "packages", "contracts", "src", "shortcuts.ts"), "utf8");
  const body = /switch \(command\) \{([\s\S]*?)\n\s*default:/.exec(source)?.[1] ?? "";
  return [...body.matchAll(/case "([^"]+)":/g)].map((match) => match[1]);
};

// A placeholder, as in `restore-<id>` or `settings-<section>`, stands for any id or a registered one.
const controlExists = (name: string) => {
  const parts = name.split(/<[^<>]+>/u);
  if (parts.length === 1) return isControlId(name);
  const escaped = parts.map((part) => part.replaceAll(".", "\\."));
  const pattern = new RegExp(`^${escaped.join("[\\w:.-]+")}$`, "u");
  return isControlId(parts.join("x")) || namedControls.some((id) => pattern.test(id));
};

const verificationReferences = featureReferences();

test("the feature-map extractor reads command syntax, not prose", () => {
  const found = referencesInMarkdown(
    [
      "In prose, command missing, run missing and control=missing are not references.",
      '`$I command openSettings`; `openMenu item=12`; `command: "navigate"`; `run search`',
      '`click control=read`; `data-control="save-as-space"`; `control archive`',
    ].join("\n"),
  );
  expect(found.commands).toEqual(["click", "navigate", "openMenu", "openSettings", "search"]);
  expect(found.controls).toEqual(["archive", "read", "save-as-space"]);
});

test("a dev:app library next to .dev is not verification scratch", () => {
  expect(mentions(electron(`electron . --user-data-dir=${devDir}-library`))).toBe(false);
  expect(mentions(electron(`electron . --user-data-dir=${devDir}${sep}verify-inkling`))).toBe(true);
});

test("only an Electron process stops the settle of a worktree whose path names electron", () => {
  const worktree = `${sep}w${sep}inkling-electron-bump`;
  const named = (command: string) => ({ pid: 1, name: "", command });
  const editor = named(`node ${worktree}${sep}node_modules${sep}typescript${sep}tsserver.js`);
  const app = named(`${worktree}${sep}node_modules${sep}electron${sep}dist${sep}electron .`);
  expect(worktreeApp([editor], worktree)).toBeUndefined();
  expect(worktreeApp([editor, app], worktree)).toBe(app);
});

test("a command never guesses between several runs", () => {
  const [mine, theirs] = [{ runId: "a" }, { runId: "b" }];
  expect(pickRun([mine])).toBe(mine);
  expect(pickRun([mine, theirs], "b")).toBe(theirs);
  expect(() => pickRun([mine, theirs])).toThrow("INKLING_RUN");
  expect(() => pickRun([mine], "b")).toThrow("no run b");
  expect(() => pickRun([])).toThrow("launch");
});

test("the agents skills tree matches the Claude skills tree", async () => {
  const read = async (root: string) =>
    Object.fromEntries(
      await Promise.all(
        readdirSync(root, { recursive: true, withFileTypes: true })
          .filter((entry) => entry.isFile())
          .map(async (entry) => {
            const path = join(entry.parentPath, entry.name);
            return [path.slice(root.length), await Bun.file(path).text()] as const;
          }),
      ),
    );
  const skills = (tree: string) => join(import.meta.dir, "..", "..", tree, "skills");
  const [agents, claude] = await Promise.all([read(skills(".agents")), read(skills(".claude"))]);
  expect(agents).toEqual(claude);
});

// These take the mouse and keyboard from whoever is using the computer, one agent at a time.
test("no skill, tool or guide drives the desktop through the OS", () => {
  const banned = /agent-desktop|xdotool|SendKeys|SendInput|robotjs|nut-js/iu;
  const places = [".agents/skills", "tools", "docs", ".github"].flatMap((directory) =>
    filesIn(join(root, directory)).filter((path) => !path.includes("node_modules")),
  );
  const found = [...places, join(root, "AGENTS.md")].filter(
    (path) => path !== import.meta.path && banned.test(readFileSync(path, "utf8")),
  );
  expect(found).toEqual([]);
});

test("the feature map dates its last pass once, in the README", () => {
  const features = join(root, ".agents", "skills", "verify-inkling", "features");
  const dated = readdirSync(features).flatMap((name) => {
    const status = /Status: .*/u.exec(readFileSync(join(features, name), "utf8"))?.[0] ?? "";
    return /\b20\d\d-\d\d-\d\d\b/u.test(status)
      ? [`${name}: drop the date from its Status line and update "Last full pass" in README.md`]
      : [];
  });
  expect(dated).toEqual([]);
});

test("verification features name only commands the app defines", () => {
  const defined = new Set([...Object.keys(shortcuts), ...parseActionCommands()]);
  const missing = verificationReferences.commands.flatMap(({ name, file, line }) =>
    defined.has(name) ? [] : [`${file}:${line}: ${name}`],
  );
  expect(missing).toEqual([]);
});

test("verification features name only registered controls", () => {
  const missing = verificationReferences.controls.flatMap(({ name, file, line }) =>
    controlExists(name) ? [] : [`${file}:${line}: ${name}`],
  );
  expect(missing).toEqual([]);
});

// Shuffle, region screenshots and item notes all shipped before the map had a word on them.
test("the feature map has every command and control the app defines", () => {
  const features = join(root, ".agents", "skills", "verify-inkling", "features");
  const spans = filesIn(features)
    .filter((path) => path.endsWith(".md"))
    .flatMap((path) => markdownCodeSpans(readFileSync(path, "utf8")).map(({ text }) => text));
  const words = new Set(spans.flatMap((text) => text.split(/[^\w-]+/u)));
  const missing = [...Object.keys(shortcuts), ...namedControls]
    .filter((name) => !words.has(name))
    .map((name) => `${name}: add it to a recipe in features/, or to "Not covered" in README.md`);
  expect(missing).toEqual([]);
});
