import * as stylex from "@stylexjs/stylex";

// StyleX emits narrower max-width queries after wider ones, so the narrower wins where
// they overlap. Keep other queries exclusive of each other.
export const media = stylex.defineConsts({
  tablet: "@media (max-width: 900px)",
  compact: "@media (max-width: 760px)",
  phone: "@media (max-width: 600px)",
  reduced: "@media (prefers-reduced-motion: reduce)",
  hover: "@media (hover: hover)",
});

export const site = stylex.defineVars({
  sans: '"Epilogue", ui-sans-serif, system-ui, sans-serif',
  serif: '"Lora", ui-serif, Georgia, serif',
  mono: '"DM Mono", ui-monospace, monospace',
  ease: "cubic-bezier(0.22, 1, 0.36, 1)",
});
