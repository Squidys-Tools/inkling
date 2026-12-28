import { BookmarkIcon, Icon, XIcon } from "inkling-ui/icons";
import { Glass } from "inkling-ui";
import * as stylex from "@stylexjs/stylex";
import { cardColor, color, font, motion, radius, text } from "inkling-ui/tokens.stylex";
import { search } from "../library/search.ts";
import { openSpaceDraft } from "../shell/spaceDraft.ts";
import { AnimatedCount } from "./AnimatedCount.tsx";

/** Under the bar while a search is pinned: the query, how many matched, and a way to keep it. */
export function FilterRow({ query, count }: { query: string; count: number | null }) {
  return (
    <div {...stylex.props(styles.row)}>
      <Glass style={styles.chip}>
        <span {...stylex.props(styles.query)}>{query}</span>
        <button
          type="button"
          aria-label="Clear search"
          title="Clear search"
          data-control="clear-search"
          onClick={() => search.clear()}
          {...stylex.props(styles.clear)}
        >
          <Icon icon={XIcon} size={13} />
        </button>
      </Glass>
      <div {...stylex.props(styles.summary)}>
        {count !== null && (
          <span>
            <AnimatedCount value={count} /> {count === 1 ? "result" : "results"}
          </span>
        )}
        <button
          type="button"
          data-control="save-as-space"
          onClick={() => openSpaceDraft(query)}
          {...stylex.props(styles.save)}
        >
          <Icon icon={BookmarkIcon} size={13} />
          Save as Trail
        </button>
      </div>
    </div>
  );
}

const styles = stylex.create({
  row: {
    position: "absolute",
    top: "88px",
    left: "14px",
    right: "14px",
    zIndex: 2,
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    columnGap: "12px",
    height: "44px",
    paddingBottom: "6px",
    pointerEvents: "none",
  },
  chip: {
    display: "flex",
    alignItems: "center",
    columnGap: "6px",
    minWidth: 0,
    height: "30px",
    paddingLeft: "12px",
    paddingRight: "5px",
    borderRadius: radius.round,
    pointerEvents: "auto",
  },
  query: {
    minWidth: 0,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    fontFamily: font.body,
    fontSize: text.md,
    lineHeight: "16px",
    fontWeight: 500,
    color: color.ink,
  },
  // A 20px target for a 13px glyph, so the clear is easy to hit without crowding the query.
  clear: {
    display: "grid",
    flexShrink: 0,
    placeItems: "center",
    width: "20px",
    height: "20px",
    appearance: "none",
    padding: 0,
    borderWidth: 0,
    borderRadius: radius.round,
    backgroundColor: {
      default: "transparent",
      ":hover": color.overlayActive,
      ":active": color.hover,
    },
    color: { default: color.muted, ":hover": color.inkStrong },
    cursor: "pointer",
    transitionProperty: "color, background-color",
    transitionDuration: motion.micro,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
  },
  summary: {
    display: "flex",
    flexShrink: 0,
    alignItems: "center",
    columnGap: "10px",
    fontFamily: font.mono,
    fontSize: text.sm,
    lineHeight: "16px",
    fontVariantNumeric: "tabular-nums",
    whiteSpace: "nowrap",
    color: color.muted,
  },
  save: {
    display: "flex",
    alignItems: "center",
    columnGap: "6px",
    height: "28px",
    appearance: "none",
    paddingBlock: 0,
    paddingInline: "10px",
    borderWidth: 0,
    borderRadius: radius.round,
    backgroundColor: {
      default: "transparent",
      ":hover": color.accentSoft,
      ":active": color.accentSoft,
    },
    fontFamily: font.body,
    fontSize: text.sm,
    fontWeight: 500,
    color: { default: color.accent, ":hover": cardColor.stampInk },
    cursor: "pointer",
    pointerEvents: "auto",
    transform: { default: "none", ":active": "scale(0.97)" },
    transitionProperty: "color, background-color, transform",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.enter,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "2px",
  },
});
