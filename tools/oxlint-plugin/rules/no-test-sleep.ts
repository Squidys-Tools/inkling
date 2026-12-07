import { defineRule, type ESTree } from "@oxlint/plugins";

const TEST_FILE = /\.test\.tsx?$/u;
const MESSAGE =
  "Wait for the real signal (job drain, lease state, or event) instead of sleeping in a test. Retries, polling and clock deltas are sleeps too.";

const isNamed = (node: ESTree.Node | null | undefined, name: string) =>
  node?.type === "Identifier" && "name" in node && node.name === name;

const isBunSleep = (node: ESTree.CallExpression) =>
  node.callee.type === "MemberExpression" &&
  !node.callee.computed &&
  isNamed(node.callee.object, "Bun") &&
  isNamed(node.callee.property, "sleep");

const nearestFunction = (node: ESTree.Node) => {
  let current: ESTree.Node | null = node.parent;
  while (current) {
    if (
      current.type === "ArrowFunctionExpression" ||
      current.type === "FunctionExpression" ||
      current.type === "FunctionDeclaration"
    )
      return current;
    current = current.parent;
  }
  return null;
};

// A timer inside a test double's method is the double's behavior; it is not the test waiting blindly.
const insideObjectCallback = (node: ESTree.Node) => {
  const enclosing = nearestFunction(node);
  return enclosing?.parent.type === "Property" || enclosing?.parent.type === "MethodDefinition";
};

const isSleepPromise = (node: ESTree.NewExpression) => {
  if (!isNamed(node.callee, "Promise")) return false;
  const [executor] = node.arguments;
  if (executor?.type !== "ArrowFunctionExpression" || !executor.expression) return false;
  const [param] = executor.params;
  if (!param || param.type !== "Identifier" || (param.name !== "resolve" && param.name !== "r")) {
    return false;
  }
  const body = executor.body;
  if (body.type !== "CallExpression" || !isNamed(body.callee, "setTimeout")) return false;
  const [callback, delay] = body.arguments;
  if (callback?.type !== "Identifier" || callback.name !== param.name) return false;
  // No delay flushes the event loop; it does not wait for time to pass.
  if (delay === undefined || (delay.type === "Literal" && delay.value === 0)) return false;
  return !insideObjectCallback(node);
};

export default defineRule({
  meta: {
    type: "problem",
    docs: { description: "Tests wait for a drain, lease state, or event rather than sleeping." },
  },
  create(context) {
    if (!TEST_FILE.test(context.filename)) return {};
    return {
      CallExpression(node) {
        if (isBunSleep(node)) context.report({ node, message: MESSAGE });
      },
      NewExpression(node) {
        if (isSleepPromise(node)) context.report({ node, message: MESSAGE });
      },
    };
  },
});
