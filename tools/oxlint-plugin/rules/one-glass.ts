import { defineRule } from "@oxlint/plugins";
import { styleProperty } from "./stylex.ts";

export default defineRule({
  meta: {
    type: "problem",
    docs: {
      description:
        "Glass is the one Glass component in packages/ui, so the three-on-screen budget can be counted.",
    },
  },
  create(context) {
    return {
      Property(node) {
        if (node.computed || node.key.type !== "Identifier") return;
        if (node.key.name !== "backdropFilter" && node.key.name !== "WebkitBackdropFilter") return;
        if (styleProperty(node.value) === null) return;
        context.report({
          node,
          message:
            "Use the Glass component from @inkling/ui instead of a backdrop-filter of your own: each is a layer the compositor redraws, and docs/tech-stack.md allows three on screen.",
        });
      },
    };
  },
});
