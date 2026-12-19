import { Icon, SearchIcon } from "@inkling/ui/icons";
import * as stylex from "@stylexjs/stylex";
import type { ComponentProps, ReactNode } from "react";
import { color, font, radius, space } from "@inkling/ui/tokens.stylex";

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
        <button
          data-control="empty-state-action"
          type="button"
          onClick={action.run}
          {...stylex.props(styles.action)}
        >
          {action.label}
        </button>
      )}
    </div>
  );
}

const styles = stylex.create({
  box: {
    position: "absolute",
    top: "132px",
    left: "14px",
    right: "14px",
    paddingBlock: "80px",
    paddingInline: "20px",
    borderRadius: radius.panel,
    borderWidth: 1,
    borderStyle: "dashed",
    borderColor: color.border,
    textAlign: "center",
  },
  icon: {
    display: "grid",
    placeItems: "center",
    width: "42px",
    height: "42px",
    marginInline: "auto",
    marginBottom: "16px",
    borderRadius: radius.round,
    backgroundColor: color.surface,
    color: color.muted,
  },
  title: {
    margin: 0,
    fontFamily: font.quote,
    fontSize: "24px",
    fontWeight: 400,
    letterSpacing: "-0.04em",
    color: color.ink,
  },
  detail: {
    marginTop: "9px",
    marginBottom: "17px",
    marginInline: 0,
    fontSize: "13px",
    color: color.inkSoft,
  },
  extra: {
    display: "flex",
    justifyContent: "center",
    marginTop: space.s2,
    marginBottom: space.s6,
    textAlign: "start",
  },
  action: {
    padding: 0,
    borderWidth: 0,
    backgroundColor: "transparent",
    fontSize: "13px",
    color: color.accent,
    textDecoration: "underline",
    textUnderlineOffset: "3px",
    cursor: "pointer",
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "3px",
  },
});
