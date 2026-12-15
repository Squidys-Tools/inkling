const BINARY_ARTIFACT = /(?:\.(?:db|sqlite3?|onnx|safetensors|gguf)|-(?:wal|shm))$/i;
const ALLOWED_BENCHMARK_RESULTS = new Set([
  "benchmarks/results/results-latest.json",
  "benchmarks/results/summary.md",
]);
const USER_PATH_SCAN =
  /\.(?:[cm]?[jt]sx?|jsonc?|lock|ya?ml|toml|md|html|css|py|ps1|rs|nsh|manifest|rc|patch)$/i;
const TEST_FILE = /\.test\.tsx?$/i;
const LOCALHOST_PORT = /\b(?:localhost|127\.0\.0\.1):\d{2,5}\b/i;
const USER_PATH = /(?:^|[^\w.+:-])((?:c:[\\/]+users[\\/]+|\/users\/|\/home\/)[\w.-]+)/i;
const IDENTIFIER_START = /[A-Za-z_]/;
const IDENTIFIER_PART = /[A-Za-z0-9_]/;

const blankPreservingLines = (chars: string[], start: number, end: number) => {
  for (let index = start; index < end; index++) {
    if (chars[index] !== "\n" && chars[index] !== "\r") chars[index] = " ";
  }
};

const quotedEnd = (source: string, start: number, quote: string) => {
  for (let index = start + 1; index < source.length; index++) {
    if (source[index] === "\\") index++;
    else if (source[index] === quote) return index + 1;
  }
  return source.length;
};

const charLiteralEnd = (source: string, start: number) => {
  let quote = start;
  if (source[start] === "b" && source[start + 1] === "'") quote = start + 1;
  if (source[quote] !== "'") return undefined;
  let cursor = quote + 1;
  if (cursor >= source.length) return undefined;
  if (source[cursor] === "\\") {
    cursor++;
    if (source[cursor] === "u" && source[cursor + 1] === "{") {
      cursor += 2;
      while (cursor < source.length && source[cursor] !== "}" && cursor <= quote + 12) cursor++;
      if (source[cursor] !== "}") return undefined;
      cursor++;
    } else if (source[cursor] === "x") {
      cursor += 3;
    } else {
      cursor++;
    }
  } else {
    const first = source.charCodeAt(cursor);
    const second = source.charCodeAt(cursor + 1);
    cursor += first >= 0xd800 && first <= 0xdbff && second >= 0xdc00 && second <= 0xdfff ? 2 : 1;
  }
  return source[cursor] === "'" ? cursor + 1 : undefined;
};

const rawStringEnd = (source: string, start: number) => {
  for (const prefix of ["br", "cr", "r"]) {
    if (!source.startsWith(prefix, start)) continue;
    let cursor = start + prefix.length;
    let hashes = 0;
    while (source[cursor] === "#") {
      hashes++;
      cursor++;
    }
    if (source[cursor] !== '"') continue;
    const terminator = `"${"#".repeat(hashes)}`;
    const end = source.indexOf(terminator, cursor + 1);
    return end === -1 ? source.length : end + terminator.length;
  }
  return undefined;
};

const rustLiteralEnd = (source: string, start: number) => {
  if (source[start] === '"') return quotedEnd(source, start, '"');
  if ((source[start] === "b" || source[start] === "c") && source[start + 1] === '"') {
    return quotedEnd(source, start + 1, '"');
  }
  const character = charLiteralEnd(source, start);
  if (character !== undefined) return character;
  return rawStringEnd(source, start);
};

const maskRustNonCode = (source: string) => {
  const chars = source.split("");
  let index = 0;
  while (index < source.length) {
    if (source.startsWith("//", index)) {
      const newline = source.indexOf("\n", index + 2);
      const end = newline === -1 ? source.length : newline;
      blankPreservingLines(chars, index, end);
      index = end;
    } else if (source.startsWith("/*", index)) {
      let end = index + 2;
      let depth = 1;
      while (end < source.length && depth > 0) {
        if (source.startsWith("/*", end)) {
          depth++;
          end += 2;
        } else if (source.startsWith("*/", end)) {
          depth--;
          end += 2;
        } else {
          end++;
        }
      }
      blankPreservingLines(chars, index, end);
      index = end;
    } else {
      const literal = rustLiteralEnd(source, index);
      if (literal === undefined) index++;
      else {
        blankPreservingLines(chars, index, literal);
        index = literal;
      }
    }
  }
  return chars.join("");
};

const skipWhitespace = (source: string, start: number) => {
  let cursor = start;
  while (cursor < source.length && /\s/.test(source[cursor]!)) cursor++;
  return cursor;
};

const identifierAt = (source: string, start: number) => {
  if (!IDENTIFIER_START.test(source[start] ?? "")) return undefined;
  let end = start + 1;
  while (end < source.length && IDENTIFIER_PART.test(source[end]!)) end++;
  return { text: source.slice(start, end), end };
};

const matchingDelimiter = (source: string, openIndex: number, open: string, close: string) => {
  let depth = 0;
  for (let index = openIndex; index < source.length; index++) {
    if (source[index] === open) depth++;
    else if (source[index] === close) {
      depth--;
      if (depth === 0) return index;
    }
  }
  return undefined;
};

const cfgImpliesTest = (expression: string) => {
  let cursor = 0;
  const skip = () => {
    cursor = skipWhitespace(expression, cursor);
  };
  const parseExpression = (): boolean | undefined => {
    skip();
    const start = cursor;
    if (!IDENTIFIER_START.test(expression[cursor] ?? "")) return undefined;
    cursor++;
    while (cursor < expression.length && IDENTIFIER_PART.test(expression[cursor]!)) cursor++;
    const name = expression.slice(start, cursor);
    skip();
    if ((name === "all" || name === "any" || name === "not") && expression[cursor] === "(") {
      cursor++;
      const values: boolean[] = [];
      while (cursor < expression.length) {
        skip();
        if (expression[cursor] === ")") {
          cursor++;
          break;
        }
        const value = parseExpression();
        if (value === undefined) return undefined;
        values.push(value);
        skip();
        if (expression[cursor] === ",") {
          cursor++;
        } else if (expression[cursor] === ")") {
          cursor++;
          break;
        } else {
          return undefined;
        }
      }
      if (name === "not") return false;
      if (name === "all") return values.some(Boolean);
      return values.length > 0 && values.every(Boolean);
    }
    if (expression[cursor] === "=") {
      cursor++;
      return false;
    }
    return name === "test";
  };
  const value = parseExpression();
  skip();
  return value === true && cursor === expression.length;
};

const cfgAttributeImpliesTest = (source: string, openBracket: number, closeBracket: number) => {
  let cursor = skipWhitespace(source, openBracket + 1);
  const cfg = identifierAt(source, cursor);
  if (cfg?.text !== "cfg") return false;
  cursor = skipWhitespace(source, cfg.end);
  if (source[cursor] !== "(") return false;
  const closeParenthesis = matchingDelimiter(source, cursor, "(", ")");
  if (closeParenthesis === undefined || closeParenthesis > closeBracket) return false;
  if (skipWhitespace(source, closeParenthesis + 1) !== closeBracket) return false;
  return cfgImpliesTest(source.slice(cursor + 1, closeParenthesis));
};

const rustTestModuleRanges = (source: string) => {
  const code = maskRustNonCode(source);
  const ranges: { start: number; end: number }[] = [];
  let cursor = 0;
  while (cursor < code.length) {
    if (code[cursor] !== "#") {
      cursor++;
      continue;
    }
    let itemCursor = cursor;
    let testGated = false;
    while (code[itemCursor] === "#") {
      const openBracket = skipWhitespace(code, itemCursor + 1);
      if (code[openBracket] !== "[") break;
      const closeBracket = matchingDelimiter(code, openBracket, "[", "]");
      if (closeBracket === undefined) break;
      if (cfgAttributeImpliesTest(code, openBracket, closeBracket)) testGated = true;
      itemCursor = skipWhitespace(code, closeBracket + 1);
    }
    if (!testGated) {
      cursor++;
      continue;
    }
    const visibility = identifierAt(code, itemCursor);
    if (visibility?.text === "pub") {
      itemCursor = skipWhitespace(code, visibility.end);
      if (code[itemCursor] === "(") {
        const closeParenthesis = matchingDelimiter(code, itemCursor, "(", ")");
        if (closeParenthesis === undefined) {
          cursor++;
          continue;
        }
        itemCursor = skipWhitespace(code, closeParenthesis + 1);
      }
    }
    const keyword = identifierAt(code, itemCursor);
    if (keyword?.text !== "mod") {
      cursor++;
      continue;
    }
    itemCursor = skipWhitespace(code, keyword.end);
    const name = identifierAt(code, itemCursor);
    if (!name) {
      cursor++;
      continue;
    }
    itemCursor = skipWhitespace(code, name.end);
    if (code[itemCursor] !== "{") {
      cursor++;
      continue;
    }
    const closeBrace = matchingDelimiter(code, itemCursor, "{", "}");
    if (closeBrace === undefined) cursor++;
    else {
      ranges.push({ start: itemCursor, end: closeBrace });
      cursor = closeBrace + 1;
    }
  }
  return ranges;
};

const rustTestModuleLines = (source: string) => {
  const lineStarts = [0];
  for (let index = 0; index < source.length; index++) {
    if (source[index] === "\n") lineStarts.push(index + 1);
  }
  const lineAt = (offset: number) => {
    let low = 0;
    let high = lineStarts.length;
    while (low + 1 < high) {
      const middle = Math.floor((low + high) / 2);
      if (lineStarts[middle]! <= offset) low = middle;
      else high = middle;
    }
    return low + 1;
  };
  const lines = new Set<number>();
  for (const range of rustTestModuleRanges(source)) {
    for (let line = lineAt(range.start); line <= lineAt(range.end); line++) lines.add(line);
  }
  return lines;
};

export type TrackedFileViolation =
  | { file: string; rule: "binary-artifact" | "benchmark-result" }
  | { file: string; rule: "user-path" | "localhost-port"; line: number; match: string };

export const scansUserPaths = (file: string) => {
  const name = file.slice(file.lastIndexOf("/") + 1);
  return !TEST_FILE.test(file) && (USER_PATH_SCAN.test(file) || name.startsWith("."));
};

export function findTrackedFileViolations(files: string[], read: (path: string) => string) {
  const findings: TrackedFileViolation[] = [];
  for (const name of files) {
    const file = name.replaceAll("\\", "/");
    if (BINARY_ARTIFACT.test(file)) findings.push({ file, rule: "binary-artifact" });
    if (file.startsWith("benchmarks/results/") && !ALLOWED_BENCHMARK_RESULTS.has(file)) {
      findings.push({ file, rule: "benchmark-result" });
    }
    if (!scansUserPaths(file)) continue;
    const contents = read(file);
    const rustTestLines = /\.rs$/i.test(file) ? rustTestModuleLines(contents) : undefined;
    contents.split("\n").forEach((line, index) => {
      const lineNumber = index + 1;
      if (rustTestLines?.has(lineNumber)) return;
      const match = USER_PATH.exec(line);
      if (match) {
        findings.push({ file, rule: "user-path", line: lineNumber, match: match[1]! });
      }
      const port = LOCALHOST_PORT.exec(line);
      if (port) findings.push({ file, rule: "localhost-port", line: lineNumber, match: port[0] });
    });
  }
  return findings;
}
