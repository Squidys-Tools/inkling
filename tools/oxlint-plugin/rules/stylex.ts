import { relative } from "node:path";

type Loose = {
  type: string;
  parent?: Loose | null;
  key?: Loose;
  computed?: boolean;
  name?: string;
  value?: unknown;
  callee?: Loose;
  object?: Loose;
  property?: Loose;
};

const STYLE_CALLS = new Set(["create", "keyframes", "firstThatWorks"]);

const isStyleCall = (node: Loose) =>
  node.type === "CallExpression" &&
  node.callee?.type === "MemberExpression" &&
  node.callee.object?.name === "stylex" &&
  STYLE_CALLS.has(node.callee.property?.name ?? "");

type Keyed = { computed?: boolean; key?: { type: string; name?: unknown; value?: unknown } };

/** A property's key when it is written out, not computed. */
export const keyName = (property: Keyed) => {
  if (property.computed || !property.key) return null;
  const { type, name, value } = property.key;
  const written = type === "Identifier" ? name : value;
  return typeof written === "string" ? written : null;
};

// `default`, `:hover` and `@media …` pick a variant of the property above them.
const isCondition = (key: string) =>
  key === "default" || key.startsWith(":") || key.startsWith("@");

/**
 * The CSS property a value sits under inside `stylex.create` or `stylex.keyframes`,
 * looking past conditional variants; null outside those calls.
 */
export function styleProperty(node: unknown) {
  let property: string | null = null;
  for (let current = (node as Loose).parent; current; current = current.parent) {
    if (isStyleCall(current)) return property;
    if (property === null && current.type === "Property") {
      const key = keyName(current);
      if (key !== null && !isCondition(key)) property = key;
    }
  }
  return null;
}

/** The linted file's path from where oxlint runs, the repo root, as budgets and baselines key it. */
export const repoPath = (context: { cwd: string; filename: string }) =>
  relative(context.cwd, context.filename).replaceAll("\\", "/");

type Directive = { type: string; value: string; node: { loc: { end: { line: number } } } };

/** Lines a `disable-line` or `disable-next-line` directive naming `rule` covers. */
export function suppressedLines(directives: readonly Directive[], rule: string) {
  const lines = new Set<number>();
  for (const directive of directives) {
    if (!directive.value.includes(rule)) continue;
    const line = directive.node.loc.end.line;
    if (directive.type === "disable-next-line") lines.add(line + 1);
    if (directive.type === "disable-line") lines.add(line);
  }
  return lines;
}
