import * as stylex from "@stylexjs/stylex";
import type { DragEvent } from "react";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import type { CardView } from "../library/cardModel.ts";

let ghost: HTMLDivElement | null = null;

/**
 * The picture a drag from the grid shows under the pointer: the grabbed card's thumbnail, its
 * title, and how many items it carries. Drawn once off screen and filled in as a drag starts,
 * since the browser takes the picture during dragstart. The desktop's drag out of the window is
 * main's file drag, which shows the file's icon instead.
 */
export function DragGhost() {
  return (
    <div
      ref={(element) => {
        ghost = element;
      }}
      aria-hidden="true"
      {...stylex.props(styles.ghost)}
    >
      <img alt="" data-ghost="image" {...stylex.props(styles.image)} />
      <span {...stylex.props(styles.words)}>
        <span data-ghost="title" {...stylex.props(styles.title)} />
        <span data-ghost="count" {...stylex.props(styles.count)} />
      </span>
    </div>
  );
}

export function showDragGhost(
  event: DragEvent<HTMLElement>,
  view: Pick<CardView, "image" | "title">,
  count: number,
) {
  const image = ghost?.querySelector<HTMLImageElement>('[data-ghost="image"]');
  const title = ghost?.querySelector('[data-ghost="title"]');
  const tally = ghost?.querySelector('[data-ghost="count"]');
  if (!ghost || !image || !title || !tally) return;
  // The card already drew this thumbnail, so it is decoded in time for the browser's picture.
  image.hidden = !view.image;
  if (view.image) image.src = view.image;
  title.textContent = view.title;
  tally.textContent = count > 1 ? `${count.toLocaleString()} items` : "";
  event.dataTransfer.setDragImage(ghost, 16, 16);
}

const styles = stylex.create({
  ghost: {
    position: "fixed",
    top: "-200px",
    left: 0,
    display: "flex",
    alignItems: "center",
    gap: space.s2,
    maxWidth: "220px",
    padding: space.s1,
    paddingRight: space.s3,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    borderRadius: radius.tile,
    backgroundColor: color.raised,
    pointerEvents: "none",
  },
  image: {
    flexShrink: 0,
    width: "40px",
    height: "40px",
    borderRadius: "8px",
    objectFit: "cover",
  },
  words: { display: "flex", flexDirection: "column", minWidth: 0, paddingBlock: space.s1 },
  title: {
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    fontFamily: font.body,
    fontSize: text.md,
    fontWeight: 500,
    color: color.ink,
  },
  count: { fontFamily: font.mono, fontSize: text.xs, color: color.muted },
});
