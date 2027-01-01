import * as stylex from "@stylexjs/stylex";
import { createFileRoute } from "@tanstack/react-router";
import { RuneDemoIsland } from "../demo/RuneDemoIsland.tsx";
import { seo } from "../layout/seo.ts";
import { paintColor } from "../tokens.stylex.ts";

export const Route = createFileRoute("/demo")({
  head: () =>
    seo({
      title: "Live demo — inkling",
      description: "Try inkling in your browser with a sample library.",
      path: "/demo",
    }),
  component: DemoPage,
});

function DemoPage() {
  return (
    <main id="main" tabIndex={-1} {...stylex.props(s.page)}>
      <RuneDemoIsland fullScreen />
    </main>
  );
}

const s = stylex.create({
  page: {
    paddingTop: "76px",
    backgroundColor: paintColor.night,
    minHeight: "100svh",
    boxSizing: "border-box",
  },
});
