import { defineRule } from "@oxlint/plugins";

const message =
  "Give this control a `data-control` id (or a `control` prop that forwards one) registered in `packages/contracts/src/controls.ts`, so programs can drive it with the `click` and `select` commands.";

const isStylexProps = (node: { type: string; callee?: unknown }) => {
  if (node.type !== "CallExpression") return false;
  const callee = node.callee as {
    type: string;
    object?: { name?: string };
    property?: { name?: string };
  };
  return (
    callee.type === "MemberExpression" &&
    callee.object?.name === "stylex" &&
    callee.property?.name === "props"
  );
};

export default defineRule({
  meta: {
    type: "problem",
    docs: { description: "Product rule 6: every clickable control has a name a program can use." },
  },
  create(context) {
    return {
      JSXOpeningElement(node) {
        const names = new Set<string>();
        for (const attribute of node.attributes) {
          if (attribute.type === "JSXSpreadAttribute") {
            // A forwarded props object may carry the id; a StyleX spread never does.
            if (!isStylexProps(attribute.argument)) return;
            continue;
          }
          if (attribute.name.type === "JSXIdentifier") names.add(attribute.name.name);
          else names.add(`${attribute.name.namespace.name}:${attribute.name.name.name}`);
        }
        const tag = node.name.type === "JSXIdentifier" ? node.name.name : "";
        const acts = names.has("onClick") || (tag === "select" && names.has("onChange"));
        if (acts && !names.has("data-control") && !names.has("control"))
          context.report({ node, message });
      },
    };
  },
});
