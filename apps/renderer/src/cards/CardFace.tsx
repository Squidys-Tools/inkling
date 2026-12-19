/* oxlint-disable jsx-a11y/no-noninteractive-tabindex, jsx-a11y/no-noninteractive-element-interactions -- A card holds its own buttons, so the article cannot be a button; Enter and Space open the focused card. */
import * as stylex from "@stylexjs/stylex";
import type { DragEvent, KeyboardEvent, MouseEvent, ReactNode } from "react";
import { cardColor, color, motion, radius } from "@inkling/ui/tokens.stylex";
import type { CardView } from "../library/cardModel.ts";
import type { Processing } from "../library/jobs.ts";
import { cardMarker } from "../markers.stylex.ts";
import { BookArtwork } from "./BookArtwork.tsx";
import { CardMedia } from "./CardMedia.tsx";
import { ArticleBody, CardMeta, ClipBody, WordsBody } from "./CardText.tsx";
import { CardState } from "./CardState.tsx";
import { cardKeyDown } from "./cardKeys.ts";

// The first rows load their images ahead of the rest.
const priorityCount = 8;

/** A card as it draws, apart from the library stores, so the marketing site can show real cards. */
export function CardFace({
  view,
  index,
  processing,
  onOpen,
  onRead,
  onMenu,
  onRetry,
  onDragStart,
  dimmed = false,
  children,
}: {
  view: CardView;
  index: number;
  processing: Processing | undefined;
  onOpen: () => void;
  onRead: () => void;
  onMenu: (event: MouseEvent<HTMLElement> | KeyboardEvent<HTMLElement>) => void;
  onRetry: (jobId: string) => void;
  onDragStart?: (event: DragEvent<HTMLElement>) => void;
  /** Drawn faded until hovered or focused, as the archive draws its items. */
  dimmed?: boolean;
  /** Laid over the card, outside the article so it can hold its own buttons. */
  children?: ReactNode;
}) {
  const priority = index < priorityCount;
  const artwork = !wordsAtRest[view.treatment];
  // A note, PDF or file with no picture puts its words straight on the card.
  const words = sheets.has(view.treatment) && view.media === "paper";

  return (
    <div {...stylex.props(styles.cell, cardMarker)}>
      <span {...stylex.props(styles.lift)} aria-hidden="true" />
      {/* oxlint-disable-next-line inkling/named-control -- a card opens a route, which the `navigate` command reaches at /item/<id>, and `openMenu` opens its menu. */}
      <article
        tabIndex={0}
        aria-label={`${view.kind}: ${view.title}`}
        data-bench="card"
        data-item-id={view.id}
        onClick={onOpen}
        onContextMenu={onMenu}
        draggable={Boolean(onDragStart)}
        onDragStart={onDragStart}
        onKeyDown={(event) => cardKeyDown(event, { onOpen, onMenu })}
        {...stylex.props(
          styles.card,
          !artwork && styles.words,
          shapes[view.treatment],
          words && styles.wordsHeight,
          view.treatment === "media" && styles.ratio(view.aspectRatio),
          dimmed && styles.dimmed,
        )}
      >
        {view.treatment === "article" ? (
          <ArticleBody view={view} priority={priority} />
        ) : view.treatment === "book" ? (
          <BookArtwork view={view} priority={priority} />
        ) : view.treatment === "clip" ? (
          <ClipBody view={view} />
        ) : words ? (
          <WordsBody view={view} waiting={processing?.active} />
        ) : (
          <div {...stylex.props(artwork ? styles.fill : styles.art)}>
            <CardMedia view={view} priority={priority} waiting={processing?.active} />
          </div>
        )}
        <CardMeta
          view={view}
          overlay={artwork}
          onRead={view.treatment === "article" ? onRead : undefined}
        />
        <CardState view={view} processing={processing} onRetry={onRetry} />
      </article>
      {children}
    </div>
  );
}

/**
 * Cards of words keep the meta line under their artwork. Pictures, videos and books fill the card
 * and show it over their foot while hovered or focused, so the grid stays theirs at rest.
 */
const wordsAtRest: Record<CardView["treatment"], boolean> = {
  article: true,
  quote: true,
  note: true,
  pdf: true,
  file: true,
  post: true,
  clip: true,
  media: false,
  video: false,
  book: false,
};

const sheets = new Set<CardView["treatment"]>(["note", "pdf", "file"]);

// Words grow down from the top; the meta line closes every card at the same height from its foot.
const shapes = stylex.create({
  article: { display: "flex", flexDirection: "column" },
  quote: { display: "flex", flexDirection: "column", minHeight: "220px" },
  note: { display: "flex", flexDirection: "column" },
  // A PDF's thumbnail fills a fixed card above the meta line; words alone size their own.
  pdf: { display: "flex", flexDirection: "column", height: "300px" },
  file: { display: "flex", flexDirection: "column", height: "300px" },
  post: { display: "flex", flexDirection: "column" },
  clip: { display: "flex", flexDirection: "column" },
  book: { height: "300px" },
  video: { height: "190px" },
  media: {},
});

const styles = stylex.create({
  cell: {
    position: "relative",
    boxSizing: "border-box",
    minWidth: 0,
    paddingBottom: "12px",
  },
  // The hover shadow fades in on its own layer, so hovering animates opacity
  // and transform only and never repaints the card.
  lift: {
    position: "absolute",
    top: 0,
    left: 0,
    right: 0,
    bottom: "12px",
    borderRadius: radius.card,
    boxShadow: `0 10px 24px ${cardColor.hoverShadow}`,
    opacity: { default: 0, [stylex.when.ancestor(":hover", cardMarker)]: 1 },
    transform: "translateY(-2px)",
    transitionProperty: "opacity",
    transitionDuration: motion.layout,
    transitionTimingFunction: motion.standard,
    pointerEvents: "none",
  },
  card: {
    position: "relative",
    boxSizing: "border-box",
    backgroundColor: color.surface,
    // The meta line drops its least needed words on a narrow card.
    containerType: "inline-size",
    width: "100%",
    minWidth: 0,
    overflow: "hidden",
    borderRadius: radius.card,
    cursor: "pointer",
    contain: "layout paint",
    transform: {
      default: "none",
      [stylex.when.ancestor(":hover", cardMarker)]: "translateY(-2px)",
      ":focus-visible": "translateY(-2px)",
    },
    transitionProperty: "transform",
    transitionDuration: motion.layout,
    transitionTimingFunction: motion.standard,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "3px",
  },
  dimmed: {
    opacity: {
      default: 0.5,
      [stylex.when.ancestor(":hover", cardMarker)]: 1,
      [stylex.when.ancestor(":focus-within", cardMarker)]: 1,
    },
    filter: {
      default: "grayscale(0.6)",
      [stylex.when.ancestor(":hover", cardMarker)]: "none",
      [stylex.when.ancestor(":focus-within", cardMarker)]: "none",
    },
    transitionProperty: "transform, opacity, filter",
  },
  ratio: (ratio: number) => ({ aspectRatio: ratio }),
  // A card of words sits a step above the grid inside a faint rim; pictures stay full-bleed.
  words: {
    backgroundColor: cardColor.words,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: cardColor.wordsEdge,
  },
  // Words alone take the height they need, from a short note to a long one.
  wordsHeight: { height: "auto", minHeight: "180px" },
  // The artwork of a card of words takes what the meta line leaves.
  art: {
    position: "relative",
    display: "flex",
    flexDirection: "column",
    flexGrow: 1,
    flexShrink: 0,
    flexBasis: "auto",
    minWidth: 0,
  },
  fill: { position: "absolute", inset: 0 },
});
