import * as stylex from "@stylexjs/stylex";
import { Link } from "@tanstack/react-router";
import { type } from "../landing/type.ts";
import { LiveBlot, pose } from "../pages/LiveBlot.tsx";
import { pageStyles } from "../pages/PageTop.tsx";

export function NotFound() {
  return (
    <main id="main" tabIndex={-1} {...stylex.props(pageStyles.main, styles.main)}>
      <LiveBlot pose={pose.calm} size={150} tone="ink" follow />
      <h1 {...stylex.props(type.display)}>
        Nothing <em {...stylex.props(type.accent)}>here.</em>
      </h1>
      <Link to="/" {...stylex.props(pageStyles.button)}>
        Back home
      </Link>
    </main>
  );
}

const styles = stylex.create({
  main: {
    display: "grid",
    justifyItems: "center",
    alignContent: "center",
    gap: "24px",
    minHeight: "80vh",
    textAlign: "center",
  },
});
