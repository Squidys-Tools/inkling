import { defineRule, type ESTree, type Ranged } from "@oxlint/plugins";
import { motionBudget } from "../motion-budget.ts";
import { keyName, repoPath } from "./stylex.ts";

type Kind = "frames" | "intervals" | "cardLoop" | "endless";

const what: Record<Kind, string> = {
  frames: "requestAnimationFrame calls",
  intervals: "setInterval calls",
  cardLoop: "runs on the cardFx.ts frame loop",
  endless: "endless animations",
};

const calledName = (callee: ESTree.Expression) => {
  if (callee.type === "Identifier") return callee.name;
  if (
    callee.type === "MemberExpression" &&
    !callee.computed &&
    callee.property.type === "Identifier"
  )
    return callee.property.name;
  return null;
};

// An endless CSS animation must switch off under reduced motion:
// `animationName: { default: spin, "@media (prefers-reduced-motion: reduce)": "none" }`.
const stopsWhenReduced = (style: ESTree.ObjectExpression) =>
  style.properties.some(
    (property) =>
      property.type === "Property" &&
      keyName(property) === "animationName" &&
      property.value.type === "ObjectExpression" &&
      property.value.properties.some(
        (variant) =>
          variant.type === "Property" &&
          keyName(variant) !== "default" &&
          variant.value.type === "Literal" &&
          variant.value.value === "none",
      ),
  );

export default defineRule({
  meta: {
    type: "problem",
    docs: {
      description:
        "Product rule 2: anything that draws frame after frame is listed, with its reason, in tools/oxlint-plugin/motion-budget.ts.",
    },
    // Tests pass a budget of their own; the repo uses the checked-in one.
    schema: [{ type: "object", properties: { budget: { type: "object" } } }],
  },
  create(context) {
    const found: Record<Kind, Ranged[]> = { frames: [], intervals: [], cardLoop: [], endless: [] };
    const cardLoop = new Set<string>();
    return {
      ImportDeclaration(node) {
        if (!/(?:^|\/)cardFx(?:\.ts)?$/u.test(node.source.value)) return;
        for (const specifier of node.specifiers)
          if (
            specifier.type === "ImportSpecifier" &&
            specifier.imported.type === "Identifier" &&
            (specifier.imported.name === "animate" || specifier.imported.name === "animateUncapped")
          )
            cardLoop.add(specifier.local.name);
      },
      CallExpression(node) {
        const name = calledName(node.callee);
        if (name === "requestAnimationFrame") found.frames.push(node);
        else if (name === "setInterval") found.intervals.push(node);
        else if (node.callee.type === "Identifier" && cardLoop.has(node.callee.name))
          found.cardLoop.push(node);
      },
      Property(node) {
        const key = keyName(node);
        if (key === "iterations") {
          if (node.value.type === "Identifier" && node.value.name === "Infinity")
            found.endless.push(node);
          return;
        }
        if (key !== "animationIterationCount" && key !== "animation") return;
        const value = node.value;
        const text =
          value.type === "Literal" && typeof value.value === "string"
            ? value.value
            : value.type === "TemplateLiteral"
              ? value.quasis.map((quasi) => quasi.value.raw).join("")
              : "";
        if (!/\binfinite\b/u.test(text)) return;
        found.endless.push(node);
        if (node.parent.type !== "ObjectExpression" || !stopsWhenReduced(node.parent))
          context.report({
            node,
            message:
              'An endless animation stops under reduced motion: give it `animationName: { default: …, "@media (prefers-reduced-motion: reduce)": "none" }`.',
          });
      },
      "Program:exit"(program) {
        const options = context.options[0] as { budget?: typeof motionBudget } | undefined;
        const entry = (options?.budget ?? motionBudget)[repoPath(context)];
        for (const kind of Object.keys(found) as Kind[]) {
          const allowed = entry?.[kind] ?? 0;
          const nodes = found[kind];
          if (nodes.length > allowed) {
            for (const node of nodes)
              context.report({
                node,
                message: `This file holds ${nodes.length} ${what[kind]}, and tools/oxlint-plugin/motion-budget.ts allows ${allowed}. Product rule 2 lets only its listed repaints run continuously: record this one there, with the allowance it runs under or what ends it, for a maintainer to review.`,
              });
          } else if (nodes.length < allowed) {
            context.report({
              node: program,
              message: `This file now holds ${nodes.length} ${what[kind]}: lower \`${kind}\` in its tools/oxlint-plugin/motion-budget.ts entry from ${allowed}.`,
            });
          }
        }
      },
    };
  },
});
