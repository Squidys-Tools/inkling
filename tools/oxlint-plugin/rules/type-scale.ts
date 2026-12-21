import { defineRule, type Ranged } from "@oxlint/plugins";
import { typeScaleBaseline } from "../type-scale-baseline.ts";
import { repoPath, styleProperty, suppressedLines } from "./stylex.ts";

const PIXELS = /\d(?:\.\d+)?px\b/u;

export default defineRule({
  meta: {
    type: "problem",
    docs: { description: "Font sizes come from the `text` scale in tokens.stylex.ts." },
    // Tests pass a baseline of their own; the repo uses the checked-in one.
    schema: [{ type: "object", properties: { baseline: { type: "object" } } }],
  },
  create(context) {
    const found: (Ranged & { loc: { start: { line: number } } })[] = [];
    const check = (node: (typeof found)[number], raw: boolean) => {
      if (raw && styleProperty(node) === "fontSize") found.push(node);
    };
    return {
      Literal(node) {
        check(
          node,
          (typeof node.value === "number" && node.value !== 0) ||
            (typeof node.value === "string" && PIXELS.test(node.value)),
        );
      },
      TemplateElement(node) {
        check(node, PIXELS.test(node.value.raw));
      },
      "Program:exit"(program) {
        const path = repoPath(context);
        const options = context.options[0] as { baseline?: Record<string, number> } | undefined;
        const allowed = (options?.baseline ?? typeScaleBaseline)[path] ?? 0;
        const excepted = suppressedLines(
          context.sourceCode.getDisableDirectives().directives,
          "inkling/type-scale",
        );
        // A size with a reasoned disable directive is an exception, not part of the old debt.
        const raw = found.filter((node) => !excepted.has(node.loc.start.line));
        const report = (node: Ranged) =>
          context.report({
            node,
            message: `Use a size from \`text\` in tokens.stylex.ts, or explain the exception in an oxlint-disable comment. This file may hold ${allowed} raw font sizes (tools/oxlint-plugin/type-scale-baseline.ts) and holds ${raw.length}.`,
          });
        for (const node of found) if (excepted.has(node.loc.start.line)) report(node);
        if (raw.length > allowed) for (const node of raw) report(node);
        else if (raw.length < allowed)
          context.report({
            node: program,
            message: `${path} now holds ${raw.length} raw font sizes: lower its entry in tools/oxlint-plugin/type-scale-baseline.ts from ${allowed} to ${raw.length || "nothing (delete it)"}.`,
          });
      },
    };
  },
});
