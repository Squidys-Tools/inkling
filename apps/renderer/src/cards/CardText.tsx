import { ArrowUpRightIcon, Icon, PlayIcon } from "inkling-ui/icons";
import * as stylex from "@stylexjs/stylex";
import { cardColor, color, font, kindColor, motion, radius, text } from "inkling-ui/tokens.stylex";
import { memo, use } from "react";
import { type CardView, formatDuration, metaDate } from "../library/cardModel.ts";
import { cardMarker } from "../markers.stylex.ts";
import { CardTabIndex } from "./cardKeys.ts";
import { CardImage } from "./CardMedia.tsx";
import { KindIcon } from "./KindIcon.tsx";
import { typedText } from "./TypedArtwork.tsx";

/**
 * Every card ends on this line: the kind's glyph, where the item came from and when it was
 * saved. Cards of words show it at rest; a picture keeps the whole card and shows it over its
 * foot only while hovered or focused. Beside Read, a narrow card drops the date first and then
 * the reading time, so where the article came from stays readable.
 */
export const CardMeta = memo(function CardMeta({
  view,
  overlay,
  onRead,
}: {
  view: CardView;
  overlay: boolean;
  onRead?: () => void;
}) {
  const tabIndex = use(CardTabIndex);
  const read = Boolean(onRead && view.hasArticleContent);
  return (
    <div {...stylex.props(styles.meta, overlay ? styles.overlay : styles.rest)}>
      <KindIcon kind={view.kind} size={12} />
      <span {...stylex.props(styles.origin)}>{view.origin || view.kind}</span>
      {read && view.readingMinutes && (
        <span {...stylex.props(styles.part, styles.minutes)}>
          <span aria-hidden="true" {...stylex.props(styles.dot)}>
            ·
          </span>
          {view.readingMinutes} min
        </span>
      )}
      <span {...stylex.props(styles.part, read && styles.dateBesideRead)}>
        <span aria-hidden="true" {...stylex.props(styles.dot)}>
          ·
        </span>
        {metaDate(view)}
      </span>
      {read && (
        <button
          data-control={`read-${view.id}`}
          type="button"
          tabIndex={tabIndex}
          title="Open reader"
          onClick={(event) => {
            event.stopPropagation();
            onRead?.();
          }}
          onKeyDown={(event) => event.stopPropagation()}
          {...stylex.props(styles.read)}
        >
          Read
          <Icon icon={ArrowUpRightIcon} size={12} />
        </button>
      )}
    </div>
  );
});

/** A saved page: its lead picture when it has one, its title and the start of its summary. */
export const ArticleBody = memo(function ArticleBody({
  view,
  priority,
}: {
  view: CardView;
  priority: boolean;
}) {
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
});

/**
 * A note, PDF or file with no picture, on the card's own surface: its footnote, title and
 * words, or its file's extension when it has none. The meta line names its kind.
 */
export const WordsBody = memo(function WordsBody({
  view,
  waiting,
}: {
  view: CardView;
  waiting?: boolean;
}) {
  const { title, excerpt, footnote, extension } = typedText(view, waiting);
  return (
    <div {...stylex.props(styles.words, styles.grow)}>
      {footnote && <span {...stylex.props(styles.footnote)}>{footnote}</span>}
      <h2 {...stylex.props(styles.title, !excerpt && styles.titleAlone)}>{title}</h2>
      {excerpt ? (
        <p {...stylex.props(styles.excerpt, view.kind === "Note" ? styles.note : styles.long)}>
          {excerpt}
        </p>
      ) : (
        extension && (
          <span {...stylex.props(styles.extension, extensionTones[view.kind] ?? null)}>
            .{extension}
          </span>
        )
      )}
    </div>
  );
});

/** A video with no poster: a media surface of its own, with a play glyph and its length. */
export const ClipBody = memo(function ClipBody({ view }: { view: CardView }) {
  return (
    <>
      <div {...stylex.props(styles.clip)} aria-hidden="true">
        <span {...stylex.props(styles.play)}>
          <Icon icon={PlayIcon} size={16} />
        </span>
        {view.durationSeconds !== undefined && (
          <span {...stylex.props(styles.duration)}>{formatDuration(view.durationSeconds)}</span>
        )}
      </div>
      <div {...stylex.props(styles.words)}>
        <h2 {...stylex.props(styles.title)}>{typedText(view).title}</h2>
      </div>
    </>
  );
});

const extensionTones: Partial<Record<CardView["kind"], stylex.StyleXStyles>> = stylex.create({
  PDF: { color: kindColor.pdf },
  File: { color: kindColor.file },
  Image: { color: kindColor.image },
  Video: { color: kindColor.video },
});

// The line's foot sits as far from the card's edge at rest as over a picture.
const lineHeight = "36px";

const styles = stylex.create({
  meta: {
    display: "flex",
    alignItems: "center",
    columnGap: "6px",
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
  // A strong shade right under the words, fading out above them, so they read on any picture.
  overlay: {
    position: "absolute",
    left: 0,
    right: 0,
    bottom: 0,
    zIndex: 1,
    height: "72px",
    alignItems: "flex-end",
    paddingBottom: "11px",
    backgroundImage: `linear-gradient(to top, ${cardColor.metaScrim}, ${cardColor.metaScrim} 22px, transparent)`,
    color: color.ink,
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
  part: { display: "inline-flex", columnGap: "6px", flexShrink: 0 },
  dot: { color: color.faint },
  minutes: { display: { default: "inline-flex", "@container (max-width: 250px)": "none" } },
  dateBesideRead: { display: { default: "inline-flex", "@container (max-width: 320px)": "none" } },
  read: {
    display: "inline-flex",
    flexShrink: 0,
    alignItems: "center",
    columnGap: "3px",
    marginLeft: "auto",
    height: "22px",
    appearance: "none",
    paddingBlock: 0,
    paddingInline: "9px",
    borderRadius: radius.round,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: { default: color.border, ":hover": cardColor.controlEdge },
    backgroundColor: { default: "transparent", ":hover": color.hover },
    color: { default: color.inkSoft, ":hover": color.inkStrong },
    fontFamily: font.body,
    fontSize: text.xs,
    fontWeight: 500,
    cursor: "pointer",
    transform: { default: "none", ":active": "scale(0.96)" },
    transitionProperty: "color, border-color, background-color, transform",
    transitionDuration: motion.micro,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "2px",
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
    rowGap: "6px",
    minWidth: 0,
    paddingTop: "14px",
    paddingInline: "14px",
    paddingBottom: "2px",
  },
  grow: { flexGrow: 1, minHeight: 0 },
  footnote: {
    fontFamily: font.mono,
    fontSize: text.xs,
    lineHeight: "14px",
    letterSpacing: "0.06em",
    textTransform: "uppercase",
    color: color.faint,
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
  titleAlone: { fontSize: text.xl, lineHeight: 1.2, WebkitLineClamp: 4 },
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
  // A note's words are set as the note editor sets them, and show more of themselves.
  note: { fontFamily: font.writing, fontSize: text.lg, lineHeight: 1.5, WebkitLineClamp: 7 },
  long: { WebkitLineClamp: 5 },
  extension: {
    marginTop: "auto",
    paddingTop: "18px",
    paddingBottom: "8px",
    fontFamily: font.display,
    fontSize: "40px",
    lineHeight: 1,
    fontWeight: 600,
    letterSpacing: "-0.045em",
    whiteSpace: "nowrap",
    overflow: "hidden",
    textOverflow: "ellipsis",
  },
  clip: {
    position: "relative",
    display: "grid",
    placeItems: "center",
    flexShrink: 0,
    aspectRatio: 16 / 9,
    backgroundColor: cardColor.clipGround,
  },
  play: {
    display: "grid",
    placeItems: "center",
    width: "44px",
    height: "44px",
    paddingLeft: "2px",
    boxSizing: "border-box",
    borderRadius: radius.round,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.borderStrong,
    backgroundColor: cardColor.tileButton,
    color: color.ink,
  },
  duration: {
    position: "absolute",
    top: "10px",
    left: "10px",
    paddingBlock: "5px",
    paddingInline: "8px",
    borderRadius: radius.round,
    backgroundColor: cardColor.tileButton,
    color: color.ink,
    fontFamily: font.mono,
    fontSize: text.xs,
    lineHeight: "14px",
  },
});
