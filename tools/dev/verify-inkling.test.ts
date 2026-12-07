import { readFileSync, readdirSync } from "node:fs";
import { join, sep } from "node:path";
import { expect, test } from "bun:test";
import { shortcuts } from "@inkling/contracts/shortcuts";
import {
  devDir,
  mentionsDev,
  runHasLiveProcess,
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

const controlId = /^[\w:.-]+$/u;

type ControlFamily = { pattern: RegExp; unbounded: boolean };

const escapeRegExp = (value: string) => value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

const dynamicPattern = (template: string) => {
  let source = "";
  let at = 0;
  for (const match of template.matchAll(/\$\{[^}]*\}/g)) {
    if (match.index === undefined) continue;
    source += escapeRegExp(template.slice(at, match.index));
    source += "[\\w:.-]+";
    at = match.index + match[0].length;
  }
  source += escapeRegExp(template.slice(at));
  return new RegExp(`^${source}$`, "u");
};

const readBalanced = (text: string, start: number) => {
  let depth = 0;
  let quote: string | undefined;
  let escaped = false;
  for (let at = start; at < text.length; at++) {
    const char = text[at];
    if (quote) {
      if (escaped) escaped = false;
      else if (char === "\\") escaped = true;
      else if (char === quote) quote = undefined;
      continue;
    }
    if (char === '"' || char === "'" || char === "`") {
      quote = char;
      continue;
    }
    if (char === "{") depth++;
    if (char === "}") {
      depth--;
      if (depth === 0) return text.slice(start + 1, at);
    }
  }
  return undefined;
};

const readQuoted = (text: string, start: number) => {
  const quote = text[start];
  let escaped = false;
  for (let at = start + 1; at < text.length; at++) {
    const char = text[at];
    if (escaped) escaped = false;
    else if (char === "\\") escaped = true;
    else if (char === quote) return text.slice(start, at + 1);
  }
  return undefined;
};

const skipWhitespace = (text: string, start: number) => {
  let at = start;
  while (/\s/u.test(text[at] ?? "")) at++;
  return at;
};

const controlExpressions = (text: string) => {
  const expressions: string[] = [];
  for (const match of text.matchAll(/\bdata-control\b/g)) {
    let at = skipWhitespace(text, match.index + "data-control".length);
    if (text[at] === '"' || text[at] === "'") {
      const pastQuote = skipWhitespace(text, at + 1);
      if (text[pastQuote] === ":") at = pastQuote;
    }
    const separator = text[at];
    if (separator !== "=" && separator !== ":") continue;
    at = skipWhitespace(text, at + 1);
    if (text[at] === "{") {
      const expression = readBalanced(text, at);
      if (expression !== undefined) expressions.push(expression);
    } else if (text[at] === '"' || text[at] === "'" || text[at] === "`") {
      const expression = readQuoted(text, at);
      if (expression !== undefined) expressions.push(expression);
    }
  }
  return expressions;
};

const stringLiterals = (value: string) =>
  [...value.matchAll(/"([^"]+)"/g)].map((match) => match[1]);

const posixPath = (path: string) => path.replaceAll("\\", "/");

const controlDefinitions = () => {
  const sourceFiles = [join(root, "apps", "renderer", "src"), join(root, "packages", "ui", "src")]
    .flatMap((directory) => filesIn(directory))
    .filter((path) => /\.tsx?$/u.test(path) && !/\.test\.tsx?$/u.test(path));
  const sources = new Map(sourceFiles.map((path) => [path, readFileSync(path, "utf8")]));
  const exact = new Set<string>();
  const templates: { template: string; file: string }[] = [];
  const forwardedControlFiles = new Set<string>();
  let segmentedNames = false;
  let sizeControls = false;

  for (const [path, source] of sources) {
    for (const expression of controlExpressions(source)) {
      const expressionTemplates = [...expression.matchAll(/`((?:\\.|[^`\\])*)`/g)].map(
        (match) => match[1],
      );
      const withoutTemplates = expression.replace(/`(?:\\.|[^`\\])*`/g, "");
      for (const match of withoutTemplates.matchAll(/["']([\w:.-]+)["']/g))
        if (controlId.test(match[1])) exact.add(match[1]);
      if (expression.trim() === "control") forwardedControlFiles.add(path);
      if (expression.trim() === "name") segmentedNames = true;
      if (expressionTemplates.some((template) => /\$\{\s*control\s*\}/u.test(template)))
        sizeControls = true;
      for (const template of expressionTemplates) templates.push({ template, file: path });
    }
  }

  for (const path of forwardedControlFiles) {
    const source = sources.get(path) ?? "";
    for (const match of source.matchAll(/\bcontrol="([^"]+)"/g)) exact.add(match[1]);
  }

  const componentControls = (component: string) => {
    const values = new Set<string>();
    for (const source of sources.values())
      for (const match of source.matchAll(new RegExp(`<${component}\\b[\\s\\S]*?/>`, "g"))) {
        const control = /\b(?:name|control)="([^"]+)"/u.exec(match[0]);
        if (control) values.add(control[1]);
      }
    return values;
  };

  if (segmentedNames) for (const name of componentControls("SegmentedControl")) exact.add(name);
  if (sizeControls)
    for (const control of componentControls("SizeStepper")) {
      exact.add(`${control}-smaller`);
      exact.add(`${control}-larger`);
    }

  const families: ControlFamily[] = [];
  // Bounded templates are expanded above so a renamed member fails; unbounded ones carry live ids.
  for (const { template, file } of templates) {
    if (!template.includes("${")) {
      if (controlId.test(template)) exact.add(template);
      continue;
    }
    let enumerable = /\$\{\s*control\s*\}/u.test(template);
    const normalized = posixPath(file);
    const source = sources.get(file) ?? "";
    if (normalized.endsWith("shell/AddChoices.tsx") && template.startsWith("add-")) {
      const union = /type\s+Choice\s*=\s*\{[\s\S]*?\bid\s*:\s*([^;]+);/u.exec(source)?.[1] ?? "";
      for (const id of stringLiterals(union))
        exact.add(`add-${id === "screen" ? "screenshot" : id}`);
      enumerable = true;
    }
    if (normalized.endsWith("settings/SettingsSheet.tsx") && template === "settings-${id}") {
      const sectionsPath = [...sources.keys()].find((path) =>
        posixPath(path).endsWith("settings/sections.ts"),
      );
      const sectionsSource = sectionsPath ? (sources.get(sectionsPath) ?? "") : "";
      const rail = /railSections\s*=\s*\[([\s\S]*?)\]\s*as const/u.exec(sectionsSource)?.[1] ?? "";
      for (const match of rail.matchAll(/\bid:\s*"([^"]+)"/g)) exact.add(`settings-${match[1]}`);
      enumerable = true;
    }
    if (normalized.endsWith("item/ItemView.tsx") && template === "section-${target}") {
      const union = /type\s+Section\s*=\s*([^;]+);/u.exec(source)?.[1] ?? "";
      for (const id of stringLiterals(union)) exact.add(`section-${id}`);
      enumerable = true;
    }
    families.push({ pattern: dynamicPattern(template), unbounded: !enumerable });
  }
  return { exact, families };
};

const controlExists = (
  name: string,
  definitions: { exact: Set<string>; families: ControlFamily[] },
) => {
  if (definitions.exact.has(name)) return true;
  const templated = /<[^<>]+>/u.test(name);
  const sample = name.replace(/<[^<>]+>/g, "x");
  return definitions.families.some(
    (family) => (templated || family.unbounded) && family.pattern.test(sample),
  );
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
  expect(mentionsDev(electron(`electron . --user-data-dir=${devDir}-library`))).toBe(false);
  expect(mentionsDev(electron(`electron . --user-data-dir=${devDir}${sep}verify-inkling`))).toBe(
    true,
  );
});

test("only an Electron process stops the settle of a worktree whose path names electron", () => {
  const worktree = `${sep}w${sep}inkling-electron-bump`;
  const named = (command: string) => ({ pid: 1, name: "", command });
  const editor = named(`node ${worktree}${sep}node_modules${sep}typescript${sep}tsserver.js`);
  const app = named(`${worktree}${sep}node_modules${sep}electron${sep}dist${sep}electron .`);
  expect(worktreeApp([editor], worktree)).toBeUndefined();
  expect(worktreeApp([editor, app], worktree)).toBe(app);
});

test("a live launcher keeps a run active before Electron's pid is recorded", () => {
  expect(runHasLiveProcess({ launcherPid: 41 }, new Set([41]))).toBe(true);
});

test("a live Electron process keeps a run active", () => {
  expect(runHasLiveProcess({ electronPid: 42 }, new Set([42]))).toBe(true);
});

test("a stale run does not count as active", () => {
  expect(runHasLiveProcess({ launcherPid: 41, electronPid: 42 }, new Set([99]))).toBe(false);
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

test("verification features name only commands the app defines", () => {
  const defined = new Set([...Object.keys(shortcuts), ...parseActionCommands()]);
  const missing = verificationReferences.commands.flatMap(({ name, file, line }) =>
    defined.has(name) ? [] : [`${file}:${line}: ${name}`],
  );
  expect(missing).toEqual([]);
});

test("verification features name only controls the renderer defines", () => {
  const definitions = controlDefinitions();
  const missing = verificationReferences.controls.flatMap(({ name, file, line }) =>
    controlExists(name, definitions) ? [] : [`${file}:${line}: ${name}`],
  );
  expect(missing).toEqual([]);
});
