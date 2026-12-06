import { defineRule, type Ranged } from "@oxlint/plugins";

const TEST_FILE = /\.test\.[^/\\]+$/u;
const USER_HOME_PATH =
  /(?<![\w.])(?:\/Users\/[^/\\\s<>]+|\/home\/[^/\\\s<>]+|[a-z]:[\\/]Users[\\/][^/\\\s<>]+)(?=[\\/]|\s|$)/iu;

export default defineRule({
  meta: {
    type: "problem",
    docs: { description: "Machine-specific absolute user home paths stay out of source." },
  },
  create(context) {
    if (TEST_FILE.test(context.filename)) return {};
    const check = (node: Ranged, value: string) => {
      if (USER_HOME_PATH.test(value))
        context.report({
          node,
          message: "Use a relative or platform-resolved path, not a machine-specific user path.",
        });
    };
    return {
      Literal(node) {
        if (typeof node.value === "string") check(node, node.value);
      },
      TemplateElement(node) {
        check(node, node.value.cooked ?? node.value.raw);
      },
    };
  },
});
