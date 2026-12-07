import { defineRule } from "@oxlint/plugins";

const message =
  "Fetched HTML is untrusted: build DOM from the sanitized article tree instead of writing HTML strings.";

export default defineRule({
  meta: {
    type: "problem",
    docs: { description: "Raw HTML reaches the DOM only through the ingestion sanitizer." },
  },
  create(context) {
    return {
      AssignmentExpression(node) {
        const target = node.left;
        if (
          target.type === "MemberExpression" &&
          !target.computed &&
          target.property.type === "Identifier" &&
          (target.property.name === "innerHTML" || target.property.name === "outerHTML")
        )
          context.report({ node, message });
      },
      CallExpression(node) {
        const callee = node.callee;
        if (
          callee.type === "MemberExpression" &&
          !callee.computed &&
          callee.property.type === "Identifier" &&
          callee.property.name === "insertAdjacentHTML"
        )
          context.report({ node, message });
      },
    };
  },
});
