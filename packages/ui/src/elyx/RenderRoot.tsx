// Elyx's root component: wraps every component Elyx renders. Elyx loads this
// module uncompiled, so it uses no StyleX of its own — the styling arrives as
// the collected atomic bundle, and ./stylex.css exists only in the mirror,
// beside the mirrored copy of this file (tools/elyx/compile.ts writes it there).
/* oxlint-disable inkling/no-css-imports -- fonts and the collected atomic CSS can only reach Elyx's renders as CSS imports: Elyx runs no build and reads no StyleX in this uncompiled module. */

import "@fontsource-variable/dm-sans/index.css";
import "@fontsource/dm-mono/400.css";
import "@fontsource/dm-mono/500.css";
import "@fontsource/libre-baskerville/400.css";
import "@fontsource/libre-baskerville/400-italic.css";
import "@fontsource/source-serif-4/400.css";
import "@fontsource/source-serif-4/400-italic.css";
import "./stylex.css";

import type { ReactNode } from "react";

export function RenderRoot({ children }: { children?: ReactNode }) {
  return <div style={{ colorScheme: "dark", height: "100%" }}>{children}</div>;
}
