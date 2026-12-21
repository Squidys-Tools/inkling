/* oxlint-disable jsx-a11y/no-noninteractive-element-interactions -- A card holds its own buttons, so the article cannot be a button; Enter opens the focused card and Space previews it. */
import * as stylex from "@stylexjs/stylex";
import { type DragEvent, type KeyboardEvent, type MouseEvent, type ReactNode, use } from "react";
import { CheckIcon, Icon } from "@inkling/ui/icons";
import { cardColor, color, motion, radius } from "@inkling/ui/tokens.stylex";
import type { CardView } from "../library/cardModel.ts";
import type { Processing } from "../library/jobs.ts";
import { cardMarker } from "../markers.stylex.ts";
import { BookArtwork } from "./BookArtwork.tsx";
import { CardImage, CardMedia } from "./CardMedia.tsx";
import { CardText } from "./CardText.tsx";
import { CardState } from "./CardState.tsx";
import { CardTabIndex, cardKeyDown } from "./cardKeys.ts";

// The first rows load their images ahead of the rest.
const priorityCount = 8;

/** A card as it draws, apart from the library stores, so the marketing site can show real cards. */
export function CardFace({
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
  /** Drawn faded until hovered or focused, as the archive draws its items. */
  dimmed?: boolean;
  /** Laid over the card, outside the article so it can hold its own buttons. */
  children?: ReactNode;
}) {
  const article = view.treatment === "article";
  const tabIndex = use(CardTabIndex);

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
          shapes[view.treatment],
          view.treatment === "media" && styles.ratio(view.aspectRatio),
          view.kind === "Article" ? styles.paper : styles.surface,
          dimmed && styles.dimmed,
          selected && styles.selected,
          carried && styles.carried,
        )}
      >
        {article ? (
          view.image && (
            <div {...stylex.props(styles.strip)}>
              <CardImage view={view} priority={index < priorityCount} />
            </div>
          )
        ) : view.treatment === "book" ? (
          <BookArtwork view={view} priority={index < priorityCount} />
        ) : (
          <div {...stylex.props(view.treatment === "quote" && styles.quoteMedia)}>
            <CardMedia view={view} priority={index < priorityCount} waiting={processing?.active} />
          </div>
        )}
        {article && <CardText view={view} onRead={onRead} onOpen={onOpen} />}
        <CardState view={view} processing={processing} onRetry={onRetry} />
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
}

const shapes = stylex.create({
  article: { display: "flex", flexDirection: "column", height: "250px" },
  quote: { display: "flex", flexDirection: "column", minHeight: "250px" },
  note: { height: "300px" },
  pdf: { height: "300px" },
  file: { height: "300px" },
  book: { height: "300px" },
  video: { height: "190px" },
  media: {},
  post: {},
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
    transitionProperty: "opacity, transform, border-color",
    transitionDuration: motion.layout,
    transitionTimingFunction: motion.standard,
    outline: "none",
  },
  pickHover: { borderColor: { default: color.inkSoft, ":hover": color.accent } },
  picked: { opacity: 1, borderColor: color.accent, backgroundColor: color.accent },
  // A card the pointer is dragging, with the rest of the selection it carries.
  carried: { opacity: 0.45 },
  ratio: (ratio: number) => ({ aspectRatio: ratio }),
  surface: { backgroundColor: color.surface },
  paper: { backgroundColor: cardColor.articlePaper },
  strip: {
    position: "relative",
    height: "120px",
    flexShrink: 0,
    overflow: "hidden",
    backgroundColor: color.raised,
  },
  quoteMedia: {
    position: "relative",
    display: "flex",
    flexDirection: "column",
    flexGrow: 1,
    flexShrink: 0,
    flexBasis: "auto",
    minWidth: 0,
  },
});
