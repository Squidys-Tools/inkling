import type { DesktopBridge } from "@inkling/contracts/desktop";
import * as stylex from "@stylexjs/stylex";
import { useEffect, useState } from "react";
import { CopyIcon, Icon, MinusIcon, SquareIcon, XIcon } from "@inkling/ui/icons";
import { color, motion } from "@inkling/ui/tokens.stylex";
import { observeMaximized } from "./windowState.ts";

/** The inset caption pill, drawn on Windows and Linux. */
export function WindowControls({ actions }: { actions: DesktopBridge["window"] }) {
  const [maximized, setMaximized] = useState(false);
  useEffect(() => observeMaximized(actions, setMaximized), [actions]);
  return (
    <div role="group" aria-label="Window controls" {...stylex.props(styles.capsule)}>
      <button
        data-control="minimize-window"
        type="button"
        aria-label="Minimize"
        title="Minimize"
        onClick={() => void actions.minimize()}
        {...stylex.props(styles.control)}
      >
        <Icon
          icon={MinusIcon}
          size={12}
          strokeWidth={2}
          aria-hidden="true"
          {...stylex.props(styles.glyph)}
        />
      </button>
      <button
        data-control="maximize-window"
        type="button"
        aria-label={maximized ? "Restore window" : "Maximize window"}
        title={maximized ? "Restore window" : "Maximize window"}
        onClick={() => void actions.toggleMaximize()}
        {...stylex.props(styles.control)}
      >
        <Icon
          icon={maximized ? CopyIcon : SquareIcon}
          size={12}
          strokeWidth={2}
          aria-hidden="true"
          {...stylex.props(styles.glyph)}
        />
      </button>
      <button
        data-control="close-window"
        type="button"
        aria-label="Close window"
        title="Close window"
        onClick={() => void actions.close()}
        {...stylex.props(styles.control, styles.close)}
      >
        <Icon
          icon={XIcon}
          size={12}
          strokeWidth={2}
          aria-hidden="true"
          {...stylex.props(styles.glyph)}
        />
      </button>
    </div>
  );
}

const styles = stylex.create({
  capsule: {
    display: "flex",
    alignItems: "center",
    gap: "2px",
    boxSizing: "border-box",
    height: "32px",
    padding: "3px",
    borderRadius: "12px",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.borderStrong,
    backgroundColor: color.raised,
    color: color.ink,
    boxShadow: `inset 0 1px 0 ${color.glassEdge}, 0 4px 12px ${color.shadow}`,
    WebkitAppRegion: "no-drag",
  },
  control: {
    display: "grid",
    placeItems: "center",
    width: "36px",
    height: "24px",
    padding: 0,
    borderWidth: 0,
    borderRadius: "8px",
    color: "inherit",
    backgroundColor: {
      default: "transparent",
      ":hover": color.overlayActive,
      ":active": color.borderStrong,
    },
    outline: { default: "none", ":focus-visible": `2px solid ${color.inkStrong}` },
    outlineOffset: "-2px",
    cursor: "default",
    WebkitAppRegion: "no-drag",
    transitionProperty: "background-color, color",
    transitionDuration: motion.micro,
  },
  close: {
    backgroundColor: {
      default: "transparent",
      ":hover": color.captionClose,
      ":active": color.captionClosePressed,
    },
    color: { default: color.ink, ":hover": color.onCaptionClose, ":active": color.onCaptionClose },
  },
  glyph: {
    display: "block",
    pointerEvents: "none",
  },
});
