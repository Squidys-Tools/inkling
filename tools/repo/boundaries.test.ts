import { expect, test } from "bun:test";
import { readFileSync, readdirSync } from "node:fs";
import { join, posix, resolve } from "node:path";

const root = resolve(import.meta.dir, "../..");
const SOURCE = /\.[cm]?[jt]sx?$/;
const TEST_FILE = /\.(?:test|spec)\.[cm]?[jt]sx?$/;

type Token = {
  kind: "word" | "string" | "punct";
  value: string;
  start: number;
  line: number;
};

type ImportEdge = {
  file: string;
  specifier: string;
  line: number;
  typeOnly: boolean;
};

const multiPunctuation = ["!==", "===", "=>", "?.", "??=", "??", "&&", "||"];

function wordChar(code: number) {
  return (
    code === 36 ||
    code === 95 ||
    (code >= 48 && code <= 57) ||
    (code >= 65 && code <= 90) ||
    (code >= 97 && code <= 122)
  );
}

function tokenize(source: string): Token[] {
  const tokens: Token[] = [];
  let index = 0;
  let line = 1;
  const push = (kind: Token["kind"], value: string, start: number, tokenLine: number) => {
    tokens.push({ kind, value, start, line: tokenLine });
  };
  while (index < source.length) {
    const char = source[index];
    const code = source.charCodeAt(index);
    if (char === " " || char === "\n" || char === "\r" || char === "\t") {
      if (char === "\n") line++;
      index++;
      continue;
    }
    if (char === "/" && source[index + 1] === "/") {
      while (index < source.length && source[index] !== "\n") index++;
      continue;
    }
    if (char === "/" && source[index + 1] === "*") {
      index += 2;
      while (index < source.length && !(source[index] === "*" && source[index + 1] === "/")) {
        if (source[index] === "\n") line++;
        index++;
      }
      index = Math.min(index + 2, source.length);
      continue;
    }
    if (char === '"' || char === "'" || char === "`") {
      const quote = char;
      const start = index;
      const tokenLine = line;
      let value = "";
      index++;
      while (index < source.length) {
        const inner = source[index];
        if (inner === "\\") {
          value += source[index + 1] ?? "";
          index += 2;
          continue;
        }
        if (inner === quote) {
          index++;
          break;
        }
        if (inner === "\n") line++;
        value += inner;
        index++;
      }
      push("string", value, start, tokenLine);
      continue;
    }
    if (wordChar(code)) {
      const start = index;
      const tokenLine = line;
      while (index < source.length && wordChar(source.charCodeAt(index))) index++;
      push("word", source.slice(start, index), start, tokenLine);
      continue;
    }
    const punctuation =
      multiPunctuation.find((candidate) => source.startsWith(candidate, index)) ?? char;
    push("punct", punctuation, index, line);
    index += punctuation.length;
  }
  return tokens;
}

function statementStart(tokens: Token[], index: number) {
  return index === 0 || tokens[index - 1].value === ";";
}

function parseImports(file: string, tokens: Token[]): ImportEdge[] {
  const edges: ImportEdge[] = [];
  for (let index = 0; index < tokens.length; index++) {
    const token = tokens[index];
    if (
      token.value === "import" &&
      ![".", "?."].includes(tokens[index - 1]?.value ?? "") &&
      tokens[index + 1]?.value === "(" &&
      tokens[index + 2]?.kind === "string"
    ) {
      edges.push({
        file,
        specifier: tokens[index + 2].value,
        line: token.line,
        typeOnly: false,
      });
      continue;
    }
    if (!statementStart(tokens, index)) continue;
    if (token.value === "import") {
      let cursor = index + 1;
      const typeOnly = tokens[cursor]?.value === "type";
      if (typeOnly) cursor++;
      if (tokens[cursor]?.kind === "string") {
        edges.push({
          file,
          specifier: tokens[cursor].value,
          line: token.line,
          typeOnly,
        });
        continue;
      }
      let hasFrom = false;
      for (; cursor < tokens.length && tokens[cursor].value !== ";"; cursor++) {
        if (tokens[cursor].value === "from") hasFrom = true;
        if (tokens[cursor].kind !== "string") continue;
        if (hasFrom) {
          edges.push({
            file,
            specifier: tokens[cursor].value,
            line: token.line,
            typeOnly,
          });
        }
        break;
      }
    }
    if (token.value === "export") {
      let cursor = index + 1;
      const typeOnly = tokens[cursor]?.value === "type";
      if (typeOnly) cursor++;
      if (!["*", "{"].includes(tokens[cursor]?.value ?? "")) continue;
      let from = -1;
      for (; cursor < tokens.length && tokens[cursor].value !== ";"; cursor++) {
        if (tokens[cursor].value === "from") from = cursor;
        if (from !== -1 && tokens[cursor].kind === "string") {
          edges.push({
            file,
            specifier: tokens[cursor].value,
            line: token.line,
            typeOnly,
          });
          break;
        }
      }
    }
  }
  return edges;
}

function sourceFilesUnder(directory: string): string[] {
  const files: string[] = [];
  for (const entry of readdirSync(join(root, directory), { withFileTypes: true })) {
    const path = `${directory}/${entry.name}`;
    if (entry.isDirectory()) {
      if (!["node_modules", "dist", ".tanstack"].includes(entry.name))
        files.push(...sourceFilesUnder(path));
    } else if (SOURCE.test(entry.name)) {
      files.push(path);
    }
  }
  return files;
}

const sourceFiles = ["apps", "packages"].flatMap(sourceFilesUnder).sort();
const tokensByFile = new Map(
  sourceFiles.map((file) => [file, tokenize(readFileSync(join(root, file), "utf8"))] as const),
);
const edgesByFile = new Map(
  sourceFiles.map((file) => [file, parseImports(file, tokensByFile.get(file) ?? [])] as const),
);
const allEdges = sourceFiles.flatMap((file) => edgesByFile.get(file) ?? []);

function ownerOf(path: string) {
  const [area, owner] = path.split("/");
  return (area === "apps" || area === "packages") && owner ? `${area}/${owner}` : undefined;
}

function cleanSpecifier(specifier: string) {
  return specifier.split(/[?#]/, 1)[0];
}

function resolveRelative(file: string, specifier: string) {
  return posix.normalize(posix.join(posix.dirname(file), cleanSpecifier(specifier)));
}

function isPackage(specifier: string, name: string) {
  return specifier === name || specifier.startsWith(`${name}/`);
}

function edgeText(edge: ImportEdge) {
  return `${edge.file}:${edge.line} imports ${edge.specifier}`;
}

const deepRelative = allEdges.filter((edge) => {
  if (!edge.specifier.startsWith(".")) return false;
  const target = resolveRelative(edge.file, edge.specifier);
  const sourceOwner = ownerOf(edge.file);
  const targetOwner = ownerOf(target);
  if (!sourceOwner || !targetOwner || sourceOwner === targetOwner) return false;
  // The marketing site deliberately reuses renderer modules; every other root crosses through package exports.
  return !(sourceOwner === "apps/site" && targetOwner === "apps/renderer");
});

test("no relative import crosses into another app or package", () => {
  expect(deepRelative.map(edgeText)).toEqual([]);
});

// Storage imports in the renderer are rejected by `no-restricted-imports` in .oxlintrc.json.
test("the renderer stays out of Electron, Node, and Effect", () => {
  const violations = allEdges.filter((edge) => {
    if (!edge.file.startsWith("apps/renderer/src/") || TEST_FILE.test(edge.file)) return false;
    const effectImport = isPackage(edge.specifier, "effect");
    const connection = edge.file === "apps/renderer/src/library/connection.ts";
    const rpc = isPackage(edge.specifier, "@inkling/rpc-electron");
    return (
      !(connection && ((edge.typeOnly && effectImport) || rpc)) &&
      (isPackage(edge.specifier, "electron") ||
        edge.specifier.startsWith("@effect/") ||
        rpc ||
        edge.specifier.startsWith("node:") ||
        effectImport ||
        isPackage(edge.specifier, "@inkling/ingestion/public-host"))
    );
  });
  expect(violations.map(edgeText)).toEqual([]);
});

test("the desktop process reaches assets only through the library protocol helpers", () => {
  const allowed = new Set([
    "@inkling/library/app-content-types",
    "@inkling/library/asset-response",
    "@inkling/library/content-security-policy",
    "@inkling/library/paths",
  ]);
  const triageCheck = "apps/desktop/src/triage/session.ts";
  // The app itself must not reach the check through the command.
  const reached = allEdges.filter(
    (edge) =>
      edge.specifier.endsWith("/session.ts") &&
      ![
        triageCheck.replace("session", "cli"),
        triageCheck.replace("session", "session.test"),
      ].includes(edge.file) &&
      resolveRelative(edge.file, edge.specifier) === triageCheck,
  );
  expect(reached.map(edgeText)).toEqual([]);
  // The library service is a process of its own, which opens the library; the app only spawns it.
  const service = "apps/desktop/src/service/service.ts";
  const imported = allEdges.filter(
    (edge) =>
      edge.specifier.startsWith(".") && resolveRelative(edge.file, edge.specifier) === service,
  );
  expect(imported.map(edgeText)).toEqual([]);
  const violations = allEdges.filter((edge) => {
    if (!edge.file.startsWith("apps/desktop/src/") || TEST_FILE.test(edge.file)) return false;
    if (edge.file === service) return false;
    // `inkling triage` is its own process, which may ask the library package how a library is doing.
    if (edge.file === triageCheck && edge.specifier === "@inkling/library/library-check")
      return false;
    return isPackage(edge.specifier, "@inkling/library") && !allowed.has(edge.specifier);
  });
  expect(violations.map(edgeText)).toEqual([]);
});

test("contracts and ui stay leaf packages", () => {
  const violations = allEdges.filter((edge) => {
    if (
      !edge.file.startsWith("packages/contracts/src/") &&
      !edge.file.startsWith("packages/ui/src/")
    )
      return false;
    const target = edge.specifier.startsWith(".")
      ? resolveRelative(edge.file, edge.specifier)
      : edge.specifier;
    return (
      edge.specifier.startsWith("apps/") ||
      target.startsWith("apps/") ||
      isPackage(edge.specifier, "@inkling/library") ||
      isPackage(edge.specifier, "@inkling/jobs") ||
      isPackage(edge.specifier, "electron") ||
      edge.specifier.startsWith("node:")
    );
  });
  expect(violations.map(edgeText)).toEqual([]);
});
