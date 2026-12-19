import { ArrowUpRightIcon, Icon } from "@inkling/ui/icons";
import * as stylex from "@stylexjs/stylex";
import { cardColor, color, font, motion, radius, text } from "@inkling/ui/tokens.stylex";
import type { CardView } from "../library/cardModel.ts";
import { cardMarker } from "../markers.stylex.ts";
import { CardImage } from "./CardMedia.tsx";
import { KindIcon } from "./KindIcon.tsx";

/**
 * Every card ends on this line: the kind's glyph, where the item came from and when it was
 * saved. Cards of words show it at rest; a picture keeps the whole card and shows it over its
 * foot only while hovered or focused.
 */
export function CardMeta({
  view,
  overlay,
  onRead,
}: {
  view: CardView;
  overlay: boolean;
  onRead?: () => void;
}) {
  return (
    <div {...stylex.props(styles.meta, overlay ? styles.overlay : styles.rest)}>
      <KindIcon kind={view.kind} size={12} />
      <span {...stylex.props(styles.origin)}>{view.origin || view.kind}</span>
      <span aria-hidden="true" {...stylex.props(styles.dot)}>
        ·
      </span>
      <span {...stylex.props(styles.date)}>{view.date}</span>
      {onRead && view.hasArticleContent && (
        <button
          data-control={`read-${view.id}`}
          type="button"
          title="Open reader"
          onClick={(event) => {
            event.stopPropagation();
            onRead();
          }}
          onKeyDown={(event) => event.stopPropagation()}
          {...stylex.props(styles.read)}
        >
          Read
          {view.readingMinutes && (
            <span {...stylex.props(styles.minutes)}>· {view.readingMinutes} min</span>
          )}
          <Icon icon={ArrowUpRightIcon} size={12} />
        </button>
      )}
    </div>
  );
}

/** A saved page: its lead picture when it has one, its title and the start of its summary. */
export function ArticleBody({ view, priority }: { view: CardView; priority: boolean }) {
  return (
    <>
      {view.image && (
        <div {...stylex.props(styles.lead)}>
          <CardImage view={view} priority={priority} />
        </div>
      )}
      <div {...stylex.props(styles.words)}>
        <h2 {...stylex.props(styles.title)}>{view.title}</h2>
        {view.excerpt && <p {...stylex.props(styles.excerpt)}>{view.excerpt}</p>}
      </div>
    </>
  );
}

// The line's foot sits as far from the card's edge at rest as over a picture.
const lineHeight = "36px";

const styles = stylex.create({
  meta: {
    display: "flex",
    alignItems: "center",
    gap: "6px",
    boxSizing: "border-box",
    minWidth: 0,
    paddingInline: "14px",
    fontFamily: font.body,
    fontSize: text.xs,
    lineHeight: "14px",
    whiteSpace: "nowrap",
  },
  rest: {
    flexShrink: 0,
    height: lineHeight,
    color: color.muted,
  },
  overlay: {
    position: "absolute",
    left: 0,
    right: 0,
    bottom: 0,
    zIndex: 1,
    height: `calc(${lineHeight} + 28px)`,
    alignItems: "flex-end",
    paddingBottom: "11px",
    backgroundImage: `linear-gradient(to top, ${color.scrim}, transparent)`,
    color: color.ink,
    textShadow: `0 1px 2px ${color.shadow}`,
    pointerEvents: "none",
    opacity: {
      default: 0,
      [stylex.when.ancestor(":hover", cardMarker)]: 1,
      [stylex.when.ancestor(":focus-within", cardMarker)]: 1,
    },
    transitionProperty: "opacity",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.standard,
  },
  origin: { minWidth: 0, overflow: "hidden", textOverflow: "ellipsis" },
  dot: { flexShrink: 0, color: color.faint },
  date: { flexShrink: 0 },
  read: {
    display: "inline-flex",
    flexShrink: 0,
    alignItems: "center",
    gap: "3px",
    marginLeft: "auto",
    height: "22px",
    paddingInline: "9px",
    borderRadius: radius.round,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: { default: color.border, ":hover": cardColor.controlEdge },
    backgroundColor: { default: "transparent", ":hover": color.raised },
    color: { default: color.inkSoft, ":hover": color.inkStrong },
    fontFamily: font.body,
    fontSize: text.xs,
    fontWeight: 500,
    cursor: "pointer",
    transitionProperty: "color, border-color, background-color",
    transitionDuration: motion.micro,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "2px",
  },
  // A narrow card keeps its source readable before the reading time.
  minutes: {
    display: { default: "inline", "@container (max-width: 300px)": "none" },
    color: color.muted,
  },
  lead: {
    position: "relative",
    flexShrink: 0,
    aspectRatio: 1.91,
    overflow: "hidden",
    backgroundColor: color.raised,
  },
  words: {
    display: "flex",
    flexDirection: "column",
    gap: "6px",
    paddingTop: "14px",
    paddingInline: "14px",
    paddingBottom: "2px",
  },
  title: {
    margin: 0,
    fontFamily: font.display,
    fontSize: text.lg,
    lineHeight: 1.3,
    fontWeight: 600,
    letterSpacing: "-0.01em",
    color: color.inkStrong,
    overflowWrap: "anywhere",
    display: "-webkit-box",
    WebkitBoxOrient: "vertical",
    WebkitLineClamp: 3,
    overflow: "hidden",
  },
  excerpt: {
    margin: 0,
    fontFamily: font.body,
    fontSize: text.md,
    lineHeight: 1.45,
    color: color.muted,
    overflowWrap: "anywhere",
    display: "-webkit-box",
    WebkitBoxOrient: "vertical",
    WebkitLineClamp: 2,
    overflow: "hidden",
  },
});
