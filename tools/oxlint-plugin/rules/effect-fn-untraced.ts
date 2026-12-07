import { defineRule } from "@oxlint/plugins";

export default defineRule({
  meta: {
    type: "suggestion",
    docs: {
      description: "Reusable Effect functions skip span tracing; inline programs use Effect.gen.",
    },
  },
  create(context) {
    return {
      MemberExpression(node) {
        if (
          node.object.type === "Identifier" &&
          node.object.name === "Effect" &&
          node.property.type === "Identifier" &&
          node.property.name === "fn" &&
          !node.computed
        )
          context.report({ node, message: "Use Effect.fnUntraced for a reusable function." });
      },
    };
  },
});
