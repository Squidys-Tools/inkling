// What an error may say in the log. The log is made to be shared, so it never holds what a person
// keeps in inkling: no titles, notes, searches, links, file names or home-folder paths.

const hidden = "…";
const maxMessage = 300;
const maxFrames = 12;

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
function withoutQuotes(text: string) {
  const open = /(?<![\p{L}\d])["'`“‘«]/u.exec(text);
  if (!open) return text;
  const start = open.index;
  const end = Math.max(...[`"`, "'", "`", "”", "’", "»"].map((quote) => text.lastIndexOf(quote)));
  return text.slice(0, start) + hidden + (end > start ? text.slice(end + 1) : "");
}

/** `text` with everything that could be a person's own words, links or files taken out. */
export function scrub(text: string) {
  const plain = withoutQuotes(text.replace(/[\s\p{Cc}]+/gu, " ").trim())
    .replace(/\b(?:[a-z][a-z\d+.-]*:\/\/|data:|blob:|mailto:)\S*/giu, hidden)
    // A path can hold spaces, so nothing says where it ends.
    .replace(/(?:(?<![\p{L}\d])[a-z]:[\\/]|\\\\|(?<![^\s(=:,])~?\/(?=\S)).*$/iu, hidden)
    // Hosts, file names and addresses.
    .replace(/[\p{L}\d_@%+-]+(?:\.[\p{L}\d_@%+-]+)*\.\p{L}[\p{L}\d-]*/gu, hidden)
    // Keys, tokens and ids.
    .replace(/[\p{L}\d_-]{24,}/gu, hidden);
  return plain.length > maxMessage ? plain.slice(0, maxMessage) + hidden : plain;
}

function frames(stack: string) {
  const found: string[] = [];
  for (const line of stack.split("\n")) {
    const match = /^\s*at (?:(.*?) \()?([^()]*):(\d+):(\d+)\)?$/u.exec(line);
    if (!match) continue;
    const [, call = "", file, row, column] = match;
    const name = /(?:^node:.*|[\w.-]+\.(?:[cm]?js|tsx?))$/u.exec(file.split(/[?#]/u)[0])?.[0];
    if (!name) continue;
    const calls = call.replace(/[^\w$.<> ]/gu, "").slice(0, 80);
    found.push(`${calls ? `${calls} ` : ""}${name}:${row}:${column}`);
    if (found.length === maxFrames) break;
  }
  return found;
}

const text = (value: unknown) => (typeof value === "string" && value ? value : undefined);

/** Reads an error printed as text, such as a console message with its stack. */
export function describePrintedError(printed: string): ErrorSummary {
  const start = printed.search(/\n\s*at /u);
  const message = scrub(start < 0 ? printed : printed.slice(0, start));
  const stack = start < 0 ? [] : frames(printed.slice(start));
  return { name: "Error", message, ...(stack.length > 0 && { stack }) };
}

export function describeError(error: unknown, depth = 0): ErrorSummary {
  if (typeof error === "string") return { name: "Error", message: scrub(error) };
  if (typeof error !== "object" || error === null) return { name: typeof error };
  const { name, _tag, code, message, stack, cause, errstr, reason } = error as Record<
    string,
    unknown
  >;
  const label = [_tag, name].map(text).find((value) => value && /^[\w$]{1,60}$/u.test(value));
  const system = text(code);
  const summary: ErrorSummary = { name: label ?? "Error" };
  if (system && /^[\w-]{1,60}$/u.test(system)) summary.code = system;
  // An error with a code names the host or file it failed on, unquoted. SQLite gives its generic
  // meaning apart from the message, which can repeat a search.
  const said = summary.code ? text(errstr) : text(message);
  if (said) summary.message = scrub(said);
  const calls = frames((text(stack) ?? "").replace(text(message) ?? "", ""));
  if (calls.length > 0) summary.stack = calls;
  // Effect's SqlError keeps SQLite's own error on its reason.
  const inner = cause ?? (reason as { cause?: unknown } | null | undefined)?.cause;
  if (inner !== undefined && inner !== error && depth < 3)
    summary.cause = describeError(inner, depth + 1);
  return summary;
}
