// What an error may say in the log. The log is made to be shared, so it never holds what a person
// keeps in inkling: no titles, notes, searches, links, file names or home-folder paths.

const hidden = "…";
const maxMessage = 300;
const maxFrames = 12;
// Far past any real message; a page can print one of any length.
const longestRead = 10_000;

export type ErrorSummary = {
  name: string;
  /** A system, Node.js or SQLite code, such as ENOENT. */
  code?: string;
  message?: string;
  /** The innermost calls first, as `function file.mjs:line:column`. */
  stack?: string[];
  cause?: ErrorSummary;
};

// Messages quote what they failed on, and the quoted text can hold quotes of its own, so
// everything from the first opening quote to the last closing one goes.
function withoutQuotes(text: string, whole: boolean) {
  const open = /(?<![\p{L}\d])["'`“‘«]/u.exec(text);
  if (!open) return text;
  const start = open.index;
  const end = Math.max(...[`"`, "'", "`", "”", "’", "»"].map((quote) => text.lastIndexOf(quote)));
  return text.slice(0, start) + hidden + (whole && end > start ? text.slice(end + 1) : "");
}

const hideWords = (text: string, holds: RegExp) =>
  text
    .split(" ")
    .map((word) => (holds.test(word) ? hidden : word))
    .join(" ");

/** `text` with everything that could be a person's own words, links or files taken out. */
export function scrub(text: string) {
  const read = text.slice(0, longestRead);
  const line = withoutQuotes(read, read.length === text.length)
    .split(/[\s\p{Cc}]/u)
    .filter(Boolean)
    .join(" ");
  const linkless = hideWords(line, /:\/\/|^(?:data|blob|mailto):/iu);
  // A path can hold spaces, so nothing says where it ends.
  const pathless = linkless.replace(
    /(?:(?<![\p{L}\d])[a-z]:[\\/]|\\\\|(?<![^\s(=:,])~?\/(?=\S)).*$/iu,
    hidden,
  );
  // Hosts, file names and addresses, then keys, tokens and ids.
  const plain = hideWords(hideWords(pathless, /[\p{L}\d_]\.\p{L}/u), /[\p{L}\d_-]{24}/u);
  return plain.length > maxMessage ? plain.slice(0, maxMessage) + hidden : plain;
}

const isCall = (line: string) => /^\s*at /u.test(line);

function frames(lines: string[]) {
  const found: string[] = [];
  for (const line of lines) {
    if (line.length > 1_000 || !isCall(line)) continue;
    const match = /^\s*at (?:([^(]*) \()?([^()]*):(\d+):(\d+)\)?$/u.exec(line);
    if (!match) continue;
    const [, call = "", place, row, column] = match;
    const [address] = place.split(/[?#]/u);
    const file = address.startsWith("node:") ? address : address.split(/[\\/]/u).at(-1)!;
    if (!/^(?:node:[\w/]+|[\w.-]+\.(?:[cm]?js|tsx?))$/u.test(file)) continue;
    const calls = call.replace(/[^\w$.<> ]/gu, "").slice(0, 80);
    found.push(`${calls ? `${calls} ` : ""}${file}:${row}:${column}`);
    if (found.length === maxFrames) break;
  }
  return found;
}

const text = (value: unknown) => (typeof value === "string" && value ? value : undefined);

/** Reads an error printed as text, such as a console message with its stack. */
export function describePrintedError(printed: string): ErrorSummary {
  const lines = printed.split("\n");
  const start = lines.findIndex(isCall);
  const message = scrub((start < 0 ? lines : lines.slice(0, start)).join("\n"));
  const stack = start < 0 ? [] : frames(lines.slice(start));
  return { name: "Error", message, ...(stack.length > 0 && { stack }) };
}

export function describeError(error: unknown, depth = 0): ErrorSummary {
  if (typeof error === "string") return { name: "Error", message: scrub(error) };
  if (typeof error !== "object" || error === null) return { name: typeof error };
  const thrown = error as Record<string, unknown>;
  const { name, _tag, code, message, stack, cause, errstr, reason } = thrown;
  const label = [_tag, name].map(text).find((value) => value && /^[\w$]{1,60}$/u.test(value));
  const system = text(code);
  const summary: ErrorSummary = { name: label ?? "Error" };
  if (system && /^[\w-]{1,60}$/u.test(system)) summary.code = system;
  // An error with a code names the host or file it failed on, unquoted. SQLite gives its generic
  // meaning apart from the message, which can repeat a search.
  const said = summary.code ? text(errstr) : text(message);
  if (said) summary.message = scrub(said);
  const calls = frames((text(stack) ?? "").replace(text(message) ?? "", "").split("\n"));
  if (calls.length > 0) summary.stack = calls;
  // Effect's SqlError keeps SQLite's own error on its reason.
  const inner = cause ?? (reason as { cause?: unknown } | null | undefined)?.cause;
  if (inner !== undefined && inner !== error && depth < 3)
    summary.cause = describeError(inner, depth + 1);
  return summary;
}
