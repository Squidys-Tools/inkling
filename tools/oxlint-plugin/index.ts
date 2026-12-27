import { definePlugin } from "@oxlint/plugins";

import effectFnUntraced from "./rules/effect-fn-untraced.ts";
import motionBudget from "./rules/motion-budget.ts";
import noColorLiterals from "./rules/no-color-literals.ts";
import noCssImports from "./rules/no-css-imports.ts";
import namedControl from "./rules/named-control.ts";
import noHtmlInjection from "./rules/no-html-injection.ts";
import noLowValueComments from "./rules/no-low-value-comments.ts";
import noTestSleep from "./rules/no-test-sleep.ts";
import oneGlass from "./rules/one-glass.ts";
import requireSuppressionReason from "./rules/require-suppression-reason.ts";
import typeScale from "./rules/type-scale.ts";
import uniqueControl from "./rules/unique-control.ts";

export default definePlugin({
  meta: { name: "inkling" },
  rules: {
    "effect-fn-untraced": effectFnUntraced,
    "motion-budget": motionBudget,
    "no-color-literals": noColorLiterals,
    "no-css-imports": noCssImports,
    "named-control": namedControl,
    "no-html-injection": noHtmlInjection,
    "no-low-value-comments": noLowValueComments,
    "no-test-sleep": noTestSleep,
    "one-glass": oneGlass,
    "require-suppression-reason": requireSuppressionReason,
    "type-scale": typeScale,
    "unique-control": uniqueControl,
  },
});
