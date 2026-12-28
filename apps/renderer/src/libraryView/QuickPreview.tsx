import { Dialog } from "@base-ui/react/dialog";
import { Button, Kbd } from "inkling-ui";
import { ChevronLeftIcon, ChevronRightIcon, Icon, XIcon } from "inkling-ui/icons";
import * as stylex from "@stylexjs/stylex";
import { type KeyboardEvent, useEffect, useRef } from "react";
import { color, font, itemColor, motion, radius, space, text } from "inkling-ui/tokens.stylex";
import { BookArtwork } from "../cards/BookArtwork.tsx";
import { PostArtwork } from "../cards/PostArtwork.tsx";
import { QuoteArtwork } from "../cards/QuoteArtwork.tsx";
import { TypedArtworkFor } from "../cards/TypedArtwork.tsx";
import { useCard } from "../library/cards.ts";
import { type CardView, cardView } from "../library/cardModel.ts";
import { useLabelClock } from "../library/labelClock.ts";
import { handleCommand } from "../shell/commands.ts";

/**
 * A look at a card without leaving the grid: its picture large, its title and source. It draws
 * from the card the grid already holds, so it opens at once; the item view loads the rest.
 */
export function QuickPreview({
  id,
  open,
  onStep,
  onOpen,
  onClose,
  onClosed,
}: {
  id: string;
  open: boolean;
  onStep: (by: 1 | -1) => void;
  onOpen: () => void;
  onClose: () => void;
  /** After the fade out, when focus can go back to the grid. */
  onClosed: () => void;
}) {
  const card = useCard(id);
  const clock = useLabelClock();
  const popup = useRef<HTMLDivElement>(null);
  const gone = !card;

  useEffect(() => {
    if (!open) return;
    const stops = [
      handleCommand("previousItem", () => onStep(-1)),
      handleCommand("nextItem", () => onStep(1)),
    ];
    return () => stops.forEach((stop) => stop());
  }, [open, onStep]);
  // The item left the library while it was shown.
  useEffect(() => {
    if (gone && open) onClose();
  }, [gone, open, onClose]);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    // A focused button keeps its own Space and Enter.
    const onButton = event.target instanceof HTMLButtonElement;
    if (event.key === "ArrowLeft" || event.key === "ArrowRight")
      onStep(event.key === "ArrowLeft" ? -1 : 1);
    else if (event.key === " " && !onButton) onClose();
    else if (event.key === "Enter" && !onButton) onOpen();
    else return;
    event.preventDefault();
  };

  const view = card ? cardView(card, clock) : null;
  return (
    <Dialog.Root
      open={open && !gone}
      onOpenChange={(next) => !next && onClose()}
      onOpenChangeComplete={(next) => !next && onClosed()}
    >
      <Dialog.Portal>
        <Dialog.Backdrop {...stylex.props(styles.backdrop)} />
        <Dialog.Popup
          ref={popup}
          id="quick-preview"
          initialFocus={popup}
          finalFocus={false}
          onKeyDown={onKeyDown}
          {...stylex.props(styles.popup)}
        >
          {view && (
            <>
              <div {...stylex.props(styles.stage)}>
                <PreviewMedia view={view} />
                <Dialog.Close
                  aria-label="Close preview"
                  title="Close (Esc or Space)"
                  data-control="close-preview"
                  {...stylex.props(styles.close)}
                >
                  <Icon icon={XIcon} size={16} />
                </Dialog.Close>
              </div>
              <div {...stylex.props(styles.caption)}>
                <div {...stylex.props(styles.words)}>
                  <Dialog.Title {...stylex.props(styles.title)}>{view.title}</Dialog.Title>
                  <Dialog.Description {...stylex.props(styles.meta)}>
                    {[view.kind, view.source, view.date].filter(Boolean).join(" · ")}
                  </Dialog.Description>
                </div>
                <span aria-hidden="true" {...stylex.props(styles.hint)}>
                  <Kbd>
                    <Icon icon={ChevronLeftIcon} size={11} strokeWidth={2} />
                  </Kbd>
                  <Kbd>
                    <Icon icon={ChevronRightIcon} size={11} strokeWidth={2} />
                  </Kbd>
                </span>
                <Button data-control="preview-open" style={styles.open} onClick={onOpen}>
                  Open
                  <Kbd>Enter</Kbd>
                </Button>
              </div>
            </>
          )}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

/** The card's own artwork, drawn large: the stage's choices without its zoom or players. */
function PreviewMedia({ view }: { view: CardView }) {
  if (view.post) return <PostArtwork post={view.post} layout="stage" />;
  if (view.kind === "Quote")
    return (
      <div {...stylex.props(styles.artBox)}>
        <QuoteArtwork view={view} layout="fill" />
      </div>
    );
  if (view.kind === "Book")
    return (
      <div {...stylex.props(styles.book)}>
        <BookArtwork view={view} priority />
      </div>
    );
  if (view.image && view.kind !== "PDF")
    return (
      <img
        src={view.image}
        alt={view.imageAlt || view.title}
        decoding="async"
        {...stylex.props(styles.image)}
      />
    );
  return (
    <div {...stylex.props(styles.artBox)}>
      <TypedArtworkFor view={view} />
    </div>
  );
}

const styles = stylex.create({
  backdrop: {
    position: "fixed",
    inset: 0,
    zIndex: 60,
    backgroundColor: color.modalScrim,
    opacity: { default: 1, ":is([data-starting-style], [data-ending-style])": 0 },
    transitionProperty: "opacity",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.standard,
  },
  // A fade only: keyboard actions do not fly or scale.
  popup: {
    position: "fixed",
    top: "50%",
    left: "50%",
    zIndex: 61,
    boxSizing: "border-box",
    display: "flex",
    flexDirection: "column",
    width: "min(920px, calc(100vw - 64px))",
    overflow: "hidden",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    borderRadius: radius.frame,
    backgroundColor: color.frame,
    boxShadow: `0 24px 70px ${color.shadow}`,
    transform: "translate(-50%, -50%)",
    opacity: { default: 1, ":is([data-starting-style], [data-ending-style])": 0 },
    transitionProperty: "opacity",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.standard,
    outline: "none",
  },
  // One height for every item, so stepping never moves the caption.
  stage: {
    position: "relative",
    display: "grid",
    placeItems: "center",
    height: "min(64vh, 620px)",
    padding: space.s6,
    boxSizing: "border-box",
    overflow: "hidden",
    backgroundColor: itemColor.stage,
    backgroundImage: `radial-gradient(circle, ${itemColor.stageDot} 1px, transparent 1.2px)`,
    backgroundSize: "18px 18px",
  },
  image: {
    display: "block",
    maxWidth: "100%",
    maxHeight: "100%",
    objectFit: "contain",
    borderRadius: radius.tile,
  },
  artBox: {
    position: "relative",
    width: "min(100%, 560px)",
    height: "100%",
    overflow: "hidden",
    borderRadius: radius.tile,
    backgroundColor: color.surface,
  },
  book: { width: "min(100%, 300px)", height: "100%" },
  // Over the stage's corner, on its own ground so it shows on any picture.
  close: {
    position: "absolute",
    top: space.s3,
    right: space.s3,
    display: "grid",
    placeItems: "center",
    width: "30px",
    height: "30px",
    appearance: "none",
    padding: 0,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.glassEdge,
    borderRadius: radius.round,
    backgroundColor: { default: color.raised, ":hover": color.hover },
    boxShadow: color.glassLift,
    color: { default: color.inkSoft, ":hover": color.inkStrong },
    cursor: "pointer",
    transform: { default: "none", ":active": "scale(0.94)" },
    transitionProperty: "color, background-color, transform",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.enter,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "2px",
  },
  // Inset as far as the stage insets the picture.
  caption: {
    display: "flex",
    alignItems: "center",
    columnGap: space.s4,
    paddingBlock: space.s4,
    paddingInline: space.s6,
    borderTopWidth: 1,
    borderTopStyle: "solid",
    borderTopColor: color.border,
    fontFamily: font.body,
  },
  words: { flexGrow: 1, minWidth: 0 },
  title: {
    margin: 0,
    overflow: "hidden",
    fontFamily: font.display,
    fontSize: text.lg,
    fontWeight: 600,
    lineHeight: "20px",
    letterSpacing: "-0.01em",
    color: color.inkStrong,
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
  },
  meta: {
    marginTop: "3px",
    marginBottom: 0,
    overflow: "hidden",
    fontSize: text.sm,
    color: color.muted,
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
  },
  hint: { display: "flex", flexShrink: 0, columnGap: space.s1 },
  open: {
    flexShrink: 0,
    height: "28px",
    paddingInline: space.s2,
    gap: "6px",
    fontSize: text.sm,
    color: { default: color.muted, ":hover": color.ink },
  },
});
