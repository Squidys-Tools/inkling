import { expect, test } from "bun:test";
import { readFileSync, readdirSync, statSync } from "node:fs";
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
  dynamic: boolean;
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
        dynamic: true,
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
          dynamic: false,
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
            dynamic: false,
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
            dynamic: false,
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

function isRepoFile(path: string) {
  try {
    return statSync(join(root, path)).isFile();
  } catch {
    return false;
  }
}

function resolveRepoFile(path: string) {
  const clean = posix.normalize(cleanSpecifier(path));
  const candidates = [
    clean,
    `${clean}.ts`,
    `${clean}.tsx`,
    `${clean}.js`,
    `${clean}.jsx`,
    `${clean}.mts`,
    `${clean}.cts`,
    `${clean}.json`,
    `${clean}/index.ts`,
    `${clean}/index.tsx`,
  ];
  return candidates.find(isRepoFile);
}

type WorkspacePackage = {
  name: string;
  directory: string;
  exports: Record<string, string>;
};

function workspacePackages(): WorkspacePackage[] {
  const packages: WorkspacePackage[] = [];
  for (const area of ["apps", "packages"]) {
    for (const entry of readdirSync(join(root, area), { withFileTypes: true })) {
      if (!entry.isDirectory()) continue;
      const directory = `${area}/${entry.name}`;
      let parsed: { name?: string; exports?: Record<string, unknown> };
      try {
        parsed = JSON.parse(readFileSync(join(root, directory, "package.json"), "utf8")) as {
          name?: string;
          exports?: Record<string, unknown>;
        };
      } catch {
        continue;
      }
      if (!parsed.name || !parsed.exports) continue;
      const exports: Record<string, string> = {};
      for (const [key, value] of Object.entries(parsed.exports)) {
        if (typeof value === "string") exports[key] = value;
      }
      packages.push({ name: parsed.name, directory, exports });
    }
  }
  return packages.sort((a, b) => b.name.length - a.name.length);
}

const workspaces = workspacePackages();

function resolveWorkspaceImport(specifier: string) {
  for (const workspace of workspaces) {
    let subpath: string | undefined;
    if (specifier === workspace.name) subpath = ".";
    else if (specifier.startsWith(`${workspace.name}/`)) {
      subpath = `.${specifier.slice(workspace.name.length)}`;
    }
    if (!subpath) continue;
    let target = workspace.exports[subpath];
    const wildcard = workspace.exports["./*"];
    if (!target && wildcard && subpath.startsWith("./")) {
      target = wildcard.replaceAll("*", subpath.slice(2));
    }
    if (target) {
      return resolveRepoFile(posix.normalize(posix.join(workspace.directory, target)));
    }
  }
  return undefined;
}

function resolveImport(file: string, specifier: string) {
  const clean = cleanSpecifier(specifier);
  if (clean.startsWith(".")) return resolveRepoFile(resolveRelative(file, clean));
  return resolveWorkspaceImport(clean);
}

function conciseArrowRanges(tokens: Token[]): [number, number][] {
  const ranges: [number, number][] = [];
  for (let index = 0; index < tokens.length; index++) {
    if (tokens[index].value !== "=>" || tokens[index + 1]?.value === "{") continue;
    const start = index + 1;
    let parentheses = 0;
    let brackets = 0;
    let braces = 0;
    let end = tokens.length;
    for (let cursor = start; cursor < tokens.length; cursor++) {
      const value = tokens[cursor].value;
      if (value === "(") parentheses++;
      else if (value === "[") brackets++;
      else if (value === "{") braces++;
      else if (value === ")") {
        if (parentheses === 0) {
          end = cursor;
          break;
        }
        parentheses--;
      } else if (value === "]") {
        if (brackets === 0) {
          end = cursor;
          break;
        }
        brackets--;
      } else if (value === "}") {
        if (braces === 0) {
          end = cursor;
          break;
        }
        braces--;
      }
      if (parentheses === 0 && brackets === 0 && braces === 0 && (value === ";" || value === ",")) {
        end = cursor;
        break;
      }
    }
    ranges.push([tokens[start].start, tokens[end]?.start ?? Number.MAX_SAFE_INTEGER]);
  }
  return ranges;
}

function browserGuardBefore(tokens: Token[], index: number) {
  let start = 0;
  for (let cursor = index - 1; cursor >= 0; cursor--) {
    if (tokens[cursor].value === ";") {
      start = cursor + 1;
      break;
    }
  }
  for (let cursor = start; cursor + 3 < index; cursor++) {
    if (
      tokens[cursor].value === "typeof" &&
      ["window", "document"].includes(tokens[cursor + 1].value) &&
      ["===", "!=="].includes(tokens[cursor + 2].value) &&
      tokens[cursor + 3].kind === "string" &&
      tokens[cursor + 3].value === "undefined"
    ) {
      return true;
    }
  }
  return false;
}

function unconditionalBrowserGlobals(file: string) {
  const tokens = tokensByFile.get(file) ?? [];
  const deferred = conciseArrowRanges(tokens);
  const depths: number[] = [];
  let depth = 0;
  for (const token of tokens) {
    depths.push(depth);
    if (token.value === "{") depth++;
    else if (token.value === "}") depth = Math.max(0, depth - 1);
  }
  const findings: string[] = [];
  for (let index = 0; index < tokens.length; index++) {
    const token = tokens[index];
    if (!["window", "document"].includes(token.value)) continue;
    if (![".", "?."].includes(tokens[index + 1]?.value ?? "")) continue;
    if (depths[index] > 0) continue;
    if (deferred.some(([start, end]) => token.start >= start && token.start < end)) continue;
    if (browserGuardBefore(tokens, index)) continue;
    findings.push(`${file}:${token.line} accesses ${token.value}. at module top level`);
  }
  return findings;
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

test("the renderer stays out of desktop, node, and storage modules", () => {
  const violations = allEdges.filter((edge) => {
    if (!edge.file.startsWith("apps/renderer/src/") || TEST_FILE.test(edge.file)) return false;
    const effectImport = isPackage(edge.specifier, "effect");
    const allowedEffectType =
      edge.file === "apps/renderer/src/library/connection.ts" && edge.typeOnly && effectImport;
    return (
      !allowedEffectType &&
      (isPackage(edge.specifier, "@inkling/library") ||
        isPackage(edge.specifier, "@inkling/jobs") ||
        isPackage(edge.specifier, "electron") ||
        edge.specifier.startsWith("node:") ||
        isPackage(edge.specifier, "@effect/sql-sqlite-node") ||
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
  const violations = allEdges.filter((edge) => {
    if (!edge.file.startsWith("apps/desktop/src/") || TEST_FILE.test(edge.file)) return false;
    return (
      isPackage(edge.specifier, "@effect/sql-sqlite-node") ||
      (isPackage(edge.specifier, "@inkling/library") && !allowed.has(edge.specifier))
    );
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

function siteClosure() {
  const entries = sourceFilesUnder("apps/site/src");
  const files = new Set(entries);
  const queue = [...entries];
  for (let cursor = 0; cursor < queue.length; cursor++) {
    const file = queue[cursor];
    for (const edge of edgesByFile.get(file) ?? []) {
      if (edge.typeOnly || edge.dynamic) continue;
      const target = resolveImport(file, edge.specifier);
      if (target && !files.has(target)) {
        files.add(target);
        queue.push(target);
      }
    }
  }
  return files;
}

test("the marketing site's SSR closure stays browser-safe", () => {
  const closure = [...siteClosure()].sort();
  const forbidden: string[] = [];
  const browserGlobals: string[] = [];
  for (const file of closure) {
    if (!SOURCE.test(file)) continue;
    for (const edge of edgesByFile.get(file) ?? []) {
      if (edge.typeOnly || edge.dynamic) continue;
      if (isPackage(edge.specifier, "electron") || edge.specifier.startsWith("node:")) {
        forbidden.push(edgeText(edge));
      }
    }
    browserGlobals.push(...unconditionalBrowserGlobals(file));
  }
  expect({ forbidden, browserGlobals }).toEqual({ forbidden: [], browserGlobals: [] });
});
