import { defineRule } from "@oxlint/plugins";

type Node = { type: string; parent?: Node | null };

const pathTo = (node: Node) => {
  const path: Node[] = [];
  for (let at: Node | null | undefined = node; at; at = at.parent) path.unshift(at);
  return path;
};

/** Two elements show at once unless what parts them is a branch, a return or a component. */
const shownTogether = (first: Node, second: Node) => {
  const [a, b] = [pathTo(first), pathTo(second)];
  const split = a.findIndex((node, at) => node !== b[at]);
  const shared = a[split - 1]?.type;
  return shared === "JSXElement" || shared === "JSXFragment";
};

export default defineRule({
  meta: {
    type: "problem",
    docs: {
      description:
        "A control id names one control on screen: `click` and `select` run neither of two that share it.",
    },
  },
  create(context) {
    const seen = new Map<string, Node[]>();
    return {
      JSXOpeningElement(node) {
        for (const attribute of node.attributes) {
          if (attribute.type !== "JSXAttribute" || attribute.name.type !== "JSXIdentifier")
            continue;
          if (attribute.name.name !== "data-control" && attribute.name.name !== "control") continue;
          if (attribute.value?.type !== "Literal" || typeof attribute.value.value !== "string")
            continue;
          const id = attribute.value.value;
          const element = node.parent as Node;
          const others = seen.get(id) ?? [];
          if (others.some((other) => shownTogether(other, element)))
            context.report({
              node: attribute,
              message: `Another control on this screen is already \`${id}\`, so programs can reach neither. Delete the copy, or register an id of its own in \`packages/contracts/src/controls.ts\`.`,
            });
          seen.set(id, [...others, element]);
        }
      },
    };
  },
});
