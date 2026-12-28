/* oxlint-disable jsx-a11y/no-noninteractive-element-interactions -- A card holds its own buttons, so the article cannot be a button; Enter opens the focused card and Space previews it. */
import * as stylex from "@stylexjs/stylex";
import {
  type DragEvent,
  type KeyboardEvent,
  memo,
  type MouseEvent,
  type ReactNode,
  use,
} from "react";
import { CheckIcon, Icon } from "inkling-ui/icons";
import { cardColor, color, motion, radius } from "inkling-ui/tokens.stylex";
import type { CardView } from "../library/cardModel.ts";
import type { Processing } from "../library/jobs.ts";
import { cardMarker } from "../markers.stylex.ts";
import { BookArtwork } from "./BookArtwork.tsx";
import { CardMedia } from "./CardMedia.tsx";
import { ArticleBody, CardMeta, ClipBody, WordsBody } from "./CardText.tsx";
import { CardState } from "./CardState.tsx";
import { CardTabIndex, cardKeyDown } from "./cardKeys.ts";

// The first rows load their images ahead of the rest.
const priorityCount = 8;

/** A card as it draws, apart from the library stores, so the marketing site can show real cards. */
export const CardFace = memo(function CardFace({
  view,
  index,
  processing,
  onOpen,
  onPreview,
  onRead,
  onMenu,
  onRetry,
  onDragStart,
  onPick,
  onToggle,
  selected = false,
  carried = false,
  dimmed = false,
  children,
}: {
  view: CardView;
  index: number;
  processing: Processing | undefined;
  onOpen: () => void;
  /** Space shows the quick preview; without one it opens the item, as Enter does. */
  onPreview?: () => void;
  onRead: () => void;
  onMenu: (event: MouseEvent<HTMLElement> | KeyboardEvent<HTMLElement>) => void;
  onRetry: (jobId: string) => void;
  onDragStart?: (event: DragEvent<HTMLElement>) => void;
  /**
   * A click that picks the card instead of opening it, with Ctrl, Cmd or Shift held: true when
   * it took the click.
   */
  onPick?: (event: MouseEvent<HTMLElement>) => boolean;
  /** Picked in the grid's selection. */
  selected?: boolean;
  /** The circle on the card's corner, shown on hover and focus: picks or unpicks the card. */
  onToggle?: () => void;
  /** In flight in a drag from the grid. */
  carried?: boolean;
  /** Drawn faded until hovered or focused, as the Trash draws its items. */
  dimmed?: boolean;
  /** Laid over the card, outside the article so it can hold its own buttons. */
  children?: ReactNode;
}) {
  const tabIndex = use(CardTabIndex);
  const priority = index < priorityCount;
  const artwork = !wordsAtRest[view.treatment];
  // A note, PDF or file with no picture puts its words straight on the card.
  const words = sheets.has(view.treatment) && view.media === "paper";

  return (
    <div {...stylex.props(styles.cell, cardMarker)}>
      <span {...stylex.props(styles.lift)} aria-hidden="true" />
      {/* oxlint-disable-next-line inkling/named-control -- a card opens a route, which the `navigate` command reaches at /item/<id>, and `openMenu` opens its menu. */}
      <article
        tabIndex={tabIndex}
        aria-label={`${view.kind}: ${view.title}`}
        data-bench="card"
        data-item-id={view.id}
        onClick={(event) => {
          if (!onPick?.(event)) onOpen();
          // Shift's press was kept from selecting text, and from focusing, which the pick does.
          else event.currentTarget.focus({ preventScroll: true });
        }}
        onMouseDown={(event) => {
          if (onPick && event.shiftKey) event.preventDefault();
        }}
        onContextMenu={onMenu}
        draggable={Boolean(onDragStart)}
        onDragStart={onDragStart}
        onKeyDown={(event) => cardKeyDown(event, { onOpen, onMenu, onPreview })}
        {...stylex.props(
          styles.card,
          !artwork && styles.words,
          shapes[view.treatment],
          words && styles.wordsHeight,
          view.treatment === "media" && styles.ratio(view.aspectRatio),
          dimmed && styles.dimmed,
          selected && styles.selected,
          carried && styles.carried,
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
        <span aria-hidden="true" {...stylex.props(styles.edge, !artwork && styles.edgeOnRim)} />
      </article>
      {onToggle && (
        <button
          type="button"
          tabIndex={-1}
          aria-label={selected ? `Deselect ${view.title}` : `Select ${view.title}`}
          aria-pressed={selected}
          data-control={`select-${view.id}`}
          onClick={onToggle}
          {...stylex.props(styles.pick, styles.pickHover, selected && styles.picked)}
        >
          {selected && <Icon icon={CheckIcon} size={11} strokeWidth={2.5} />}
        </button>
      )}
      {children}
    </div>
  );
});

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
    // A close contact shadow under a soft wide one, so the card lifts off the grid like paper.
    boxShadow: `0 1px 3px ${cardColor.hoverShadow}, 0 14px 32px ${cardColor.hoverShadow}`,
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
    // A dark band between the card and the ring keeps the ring visible against a bright image.
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "2px",
    boxShadow: { default: "none", ":focus-visible": `0 0 0 2px ${color.app}` },
  },
  dimmed: {
    opacity: {
      default: 0.72,
      [stylex.when.ancestor(":hover", cardMarker)]: 1,
      [stylex.when.ancestor(":focus-within", cardMarker)]: 1,
    },
    filter: {
      default: "grayscale(0.35)",
      [stylex.when.ancestor(":hover", cardMarker)]: "none",
      [stylex.when.ancestor(":focus-within", cardMarker)]: "none",
    },
    transitionProperty: "transform, opacity, filter",
  },
  // Above the card's own layers, so a pale card keeps its line on a pale ground.
  edge: {
    position: "absolute",
    inset: 0,
    zIndex: 3,
    borderRadius: "inherit",
    boxShadow: `inset 0 0 0 1px ${cardColor.edge}`,
    pointerEvents: "none",
  },
  // A card of words already has a 1px rim, and an absolute box starts inside it. Laid over the
  // rim, the edge draws on the same line instead of a second one a pixel in.
  edgeOnRim: { inset: "-1px" },
  // A ring at the card's edge. Focused too, the focus ring moves out past a dark band, so a
  // focused picked card shows two rings apart.
  selected: {
    boxShadow: {
      default: `0 0 0 2px ${color.accent}`,
      ":focus-visible": `0 0 0 2px ${color.accent}, 0 0 0 4px ${color.app}`,
    },
    outlineOffset: "4px",
  },
  // Centered on the card's corner point, so it straddles the rounded corner and stays clear
  // of the cards' padding, where titles and faces start. Lifted with the card on hover.
  pick: {
    position: "absolute",
    top: "-9px",
    left: "-9px",
    zIndex: 5,
    boxSizing: "border-box",
    display: "grid",
    placeItems: "center",
    width: "18px",
    height: "18px",
    appearance: "none",
    padding: 0,
    borderWidth: "1.5px",
    borderStyle: "solid",
    borderColor: color.inkSoft,
    borderRadius: radius.round,
    backgroundColor: color.frame,
    boxShadow: `0 0 0 2px ${color.frame}`,
    color: color.onAccent,
    cursor: "pointer",
    opacity: {
      default: 0,
      [stylex.when.ancestor(":hover", cardMarker)]: 1,
      [stylex.when.ancestor(":focus-within", cardMarker)]: 1,
    },
    transform: {
      default: "none",
      [stylex.when.ancestor(":hover", cardMarker)]: "translateY(-2px)",
      [stylex.when.ancestor(":focus-within", cardMarker)]: "translateY(-2px)",
    },
    transitionProperty: "opacity, transform, border-color, background-color",
    transitionDuration: motion.layout,
    transitionTimingFunction: motion.standard,
    outline: "none",
  },
  pickHover: { borderColor: { default: color.inkSoft, ":hover": color.accent } },
  picked: { opacity: 1, borderColor: color.accent, backgroundColor: color.accent },
  // A card the pointer is dragging, with the rest of the selection it carries.
  carried: { opacity: 0.45 },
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
