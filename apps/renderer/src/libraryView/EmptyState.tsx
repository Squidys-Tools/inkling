import { Button } from "inkling-ui";
import { Icon, SearchIcon } from "inkling-ui/icons";
import * as stylex from "@stylexjs/stylex";
import type { ComponentProps, ReactNode } from "react";
import { color, font, radius, space, text } from "inkling-ui/tokens.stylex";

export function EmptyState({
  title,
  detail,
  icon = SearchIcon,
  children,
  action,
}: {
  title: string;
  detail: string;
  icon?: ComponentProps<typeof Icon>["icon"];
  children?: ReactNode;
  action?: { label: string; run: () => void };
}) {
  return (
    <div {...stylex.props(styles.box)}>
      <div {...stylex.props(styles.icon)}>
        <Icon icon={icon} size={20} />
      </div>
      <h2 {...stylex.props(styles.title)}>{title}</h2>
      <p {...stylex.props(styles.detail)}>{detail}</p>
      {children && <div {...stylex.props(styles.extra)}>{children}</div>}
      {action && (
        <Button data-control="empty-state-action" variant="outline" onClick={action.run}>
          {action.label}
        </Button>
      )}
    </div>
  );
}

const styles = stylex.create({
  // Open, with no frame: the stage around it is the boundary, so the message stands alone.
  box: {
    position: "absolute",
    top: "132px",
    left: "14px",
    right: "14px",
    paddingBlock: "72px",
    paddingInline: space.s5,
    textAlign: "center",
  },
  // Raised with an edge, since the stage it sits on is already the surface color.
  icon: {
    display: "grid",
    placeItems: "center",
    width: "44px",
    height: "44px",
    marginInline: "auto",
    marginBottom: space.s5,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    borderRadius: radius.round,
    backgroundColor: color.raised,
    color: color.muted,
  },
  title: {
    marginBlock: 0,
    marginInline: "auto",
    maxWidth: "28ch",
    fontFamily: font.quote,
    fontSize: text.xxl,
    lineHeight: 1.3,
    fontWeight: 400,
    letterSpacing: "-0.02em",
    color: color.inkStrong,
    // A long search shows whole in the no-results title.
    overflowWrap: "anywhere",
  },
  detail: {
    marginTop: "10px",
    marginBottom: space.s5,
    marginInline: "auto",
    maxWidth: "46ch",
    fontFamily: font.body,
    fontSize: text.md,
    lineHeight: 1.5,
    color: color.muted,
  },
  extra: {
    display: "flex",
    justifyContent: "center",
    marginTop: space.s2,
    marginBottom: space.s6,
    textAlign: "start",
  },
});
