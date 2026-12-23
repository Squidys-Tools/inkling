import type { LibraryCard } from "@inkling/contracts";
import type { ControlId } from "@inkling/contracts/controls";
import { Button, Kbd } from "@inkling/ui";
import { color, font, itemColor, motion, radius, space, text } from "@inkling/ui/tokens.stylex";
import * as stylex from "@stylexjs/stylex";
import { useHotkeys } from "@tanstack/react-hotkeys";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { type ReactNode, type Ref, useEffect, useLayoutEffect, useRef, useState } from "react";
import { setArchived } from "../cards/cardActions.ts";
import { describeItem } from "../item/model.ts";
import { itemQuery, useItem, useMemberships } from "../item/queries.ts";
import { Stage } from "../item/Stage.tsx";
import { useEscape } from "../item/useEscape.ts";
import { useStepBack } from "../item/navigation.ts";
import { hostname } from "../library/assets.ts";
import { toCardView } from "../library/cardModel.ts";
import { setInSpace, useSpace, useSpaces } from "../library/spaces.ts";
import { showContextMenu } from "../menu/contextMenu.tsx";
import { registerWritingFont } from "../reader/fonts.ts";
import { modal } from "../shell/commands.ts";
import { readingParagraphs } from "./reading.ts";
import {
  endShuffle,
  startShuffle,
  stepShuffle,
  stepShuffleBack,
  useShuffleSession,
} from "./session.ts";

// The reading surface sets notes in the writing face; this module loads with the Shuffle page.
registerWritingFont();

// A menu or a dialog owns the keys while it is open.
const keysElsewhere = () =>
  document.querySelector('[role="menu"]') !== null || document.querySelector(modal) !== null;

/** A user-started run through a few random items, one at a time, ending on a closing card. */
export function ShuffleView({ spaceId }: { spaceId: string | null }) {
  const current = useShuffleSession();
  const space = useSpace(spaceId);
  const navigate = useNavigate();
  const stepBack = useStepBack();
  const stale = current === null || current.spaceId !== spaceId;

  useEffect(() => {
    if (stale) void startShuffle(spaceId);
  }, [stale, spaceId]);

  const done = () => {
    endShuffle();
    stepBack(() =>
      spaceId
        ? void navigate({ to: "/space/$id", params: { id: spaceId } })
        : void navigate({ to: "/" }),
    );
  };
  useEscape(done);

  const cards = stale ? null : current.cards;
  const index = stale ? 0 : current.index;
  const card = cards?.[index];
  const closing = !card && cards !== null;

  return (
    <section aria-label="Shuffle" data-escape-scope {...stylex.props(styles.view)}>
      <header {...stylex.props(styles.header)}>
        <h1 {...stylex.props(styles.heading)}>
          Shuffle
          {space && <span {...stylex.props(styles.scope)}>{space.name}</span>}
        </h1>
        {card && cards && (
          <span {...stylex.props(styles.position)}>
            {index + 1} of {cards.length}
          </span>
        )}
        {/* The closing card holds its own way back. */}
        {!closing && (
          <Button
            aria-label="Done"
            title="Done (Esc)"
            data-control="shuffle-done"
            style={styles.done}
            onClick={done}
          >
            Done <Kbd>esc</Kbd>
          </Button>
        )}
      </header>
      {card ? (
        <Current key={card.id} card={card} next={cards?.[index + 1]} first={index === 0} />
      ) : cards ? (
        <Closing
          seen={cards.length}
          inSpace={spaceId !== null}
          error={stale ? null : current.error}
          onAgain={() => void startShuffle(spaceId)}
          onDone={done}
        />
      ) : (
        <div {...stylex.props(styles.ground)} />
      )}
    </section>
  );
}

function Current({
  card,
  next,
  first,
}: {
  card: LibraryCard;
  next: LibraryCard | undefined;
  first: boolean;
}) {
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const detail = useItem(card.id).data;
  const item = detail ? describeItem(detail) : null;
  const shown = item ?? toCardView(card);
  const memberOf = useMemberships(card.id).data ?? [];
  const regularSpaces = useSpaces().filter((option) => option.kind === "regular");
  const region = useRef<HTMLDivElement>(null);
  const spaceButton = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    region.current?.focus({ preventScroll: true });
  }, []);
  // The next item's record is ready before Next, so it can appear at once.
  useEffect(() => {
    if (next) void queryClient.prefetchQuery(itemQuery(next.id));
  }, [next, queryClient]);
  // An item deleted from elsewhere is skipped.
  useEffect(() => {
    if (detail === null) stepShuffle();
  }, [detail]);

  const chooseSpace = async () => {
    const rect = spaceButton.current?.getBoundingClientRect();
    if (!rect || !regularSpaces.length) return;
    const chosen = await showContextMenu(
      regularSpaces.map((option) => ({
        type: "item" as const,
        id: option.id,
        label: memberOf.includes(option.id)
          ? `Remove from ${option.name}`
          : `Add to ${option.name}`,
      })),
      // Clear of the button, so the menu does not sit on it.
      { x: rect.left, y: rect.top - 8 },
      "Add to a Space",
    );
    if (chosen) await setInSpace(chosen, card.id, !memberOf.includes(chosen));
    region.current?.focus({ preventScroll: true });
  };
  // Stepping back onto an item archived in this run offers Restore in its place.
  const archived = shown.archived;
  const archive = async () => {
    if (archived) await setArchived(card.id, false);
    else if (await setArchived(card.id, true)) stepShuffle();
  };
  const open = () => void navigate({ to: "/item/$id", params: { id: card.id } });

  const forward = () => !keysElsewhere() && stepShuffle();
  const back = () => !keysElsewhere() && stepShuffleBack();
  const file = () => !keysElsewhere() && void chooseSpace();
  const discard = () => !keysElsewhere() && void archive();
  useHotkeys(
    [
      { hotkey: "ArrowRight", callback: forward },
      { hotkey: "K", callback: forward },
      { hotkey: "ArrowLeft", callback: back },
      { hotkey: "S", callback: file },
      { hotkey: "A", callback: discard },
      { hotkey: "Backspace", callback: discard },
      {
        hotkey: "Enter",
        callback: (event) => {
          // A focused button or link answers Enter itself.
          if (event.target instanceof Element && event.target.closest("button, a")) return;
          if (!keysElsewhere()) open();
        },
      },
    ],
    { ignoreDefaultPrevented: true },
  );

  const site = hostname(shown.webUrl);
  const meta = [shown.kind, site ?? (shown.kind === "Note" ? null : shown.source), shown.date]
    .filter(Boolean)
    .join(" · ");
  // A note, or an article with no picture, reads better as words than as a card on the stage.
  const words =
    item && (item.kind === "Note" || item.kind === "Article") && !item.image && !item.post
      ? readingParagraphs(item.title, detail?.body.trim() || detail?.description?.trim() || "")
      : [];

  return (
    <div ref={region} tabIndex={-1} {...stylex.props(styles.body)}>
      <div {...stylex.props(styles.ground)}>
        {item && (
          <div {...stylex.props(styles.stage)}>
            {words.length > 0 ? (
              <ReadingSurface paragraphs={words} />
            ) : (
              <Stage item={item} pdfOpen={false} onClosePdf={() => {}} still />
            )}
          </div>
        )}
      </div>
      <footer {...stylex.props(styles.footer, styles.fade)}>
        <div {...stylex.props(styles.words)}>
          <h2 {...stylex.props(styles.title)}>{shown.title}</h2>
          <p {...stylex.props(styles.meta)}>{meta}</p>
        </div>
        <div {...stylex.props(styles.actions)}>
          <Action
            control={archived ? "shuffle-restore" : "shuffle-archive"}
            label={archived ? "Restore" : "Move to Trash"}
            keys="A"
            variant="quiet"
            onClick={() => void archive()}
          />
          {regularSpaces.length > 0 && (
            <Action
              ref={spaceButton}
              control="shuffle-space"
              label="Add to Space"
              keys="S"
              onClick={() => void chooseSpace()}
            />
          )}
          <Action control="shuffle-open" label="Open" keys="↵" onClick={open} />
          <span aria-hidden="true" {...stylex.props(styles.divider)} />
          <Action
            control="shuffle-previous"
            label="Previous"
            keys="←"
            variant="quiet"
            disabled={first}
            onClick={stepShuffleBack}
          />
          <Action
            control="shuffle-next"
            label="Next"
            keys="→"
            variant="primary"
            onClick={stepShuffle}
          />
        </div>
      </footer>
    </div>
  );
}

/** The item's own words on one centered page, faded at the foot when they run past it. */
function ReadingSurface({ paragraphs }: { paragraphs: readonly string[] }) {
  const page = useRef<HTMLDivElement>(null);
  const [clipped, setClipped] = useState(false);
  useLayoutEffect(() => {
    const node = page.current;
    if (!node) return;
    const observer = new ResizeObserver(() =>
      setClipped(node.scrollHeight > node.clientHeight + 1),
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, []);
  return (
    <div ref={page} {...stylex.props(styles.page, clipped && styles.clipped)}>
      {paragraphs.map((paragraph, index) => (
        // oxlint-disable-next-line react/no-array-index-key -- the paragraphs never reorder, and two may read the same.
        <p key={index} {...stylex.props(styles.paragraph)}>
          {paragraph}
        </p>
      ))}
    </div>
  );
}

function Action({
  ref,
  control,
  label,
  keys,
  variant = "outline",
  disabled = false,
  onClick,
}: {
  ref?: Ref<HTMLButtonElement>;
  control: ControlId;
  label: string;
  keys: ReactNode;
  variant?: "primary" | "outline" | "quiet";
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <Button
      ref={ref}
      variant={variant}
      data-control={control}
      disabled={disabled}
      style={styles.action}
      onClick={onClick}
    >
      {label}
      <Kbd>{keys}</Kbd>
    </Button>
  );
}

function Closing({
  seen,
  inSpace,
  error,
  onAgain,
  onDone,
}: {
  seen: number;
  inSpace: boolean;
  error: string | null;
  onAgain: () => void;
  onDone: () => void;
}) {
  const back = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    back.current?.focus({ preventScroll: true });
  }, []);
  const empty = seen === 0;
  const message =
    error ??
    (empty
      ? inSpace
        ? "Nothing in this Space to shuffle yet."
        : "Nothing to shuffle yet."
      : `That’s ${seen}.`);
  return (
    <div {...stylex.props(styles.ground, styles.closingGround)}>
      <div {...stylex.props(styles.closing, styles.fade)}>
        <p role={error ? "alert" : undefined} {...stylex.props(styles.closingTitle)}>
          {message}
        </p>
        <div {...stylex.props(styles.closingActions)}>
          {!empty && (
            <Button variant="outline" data-control="shuffle-again" onClick={onAgain}>
              Shuffle again
            </Button>
          )}
          <Button
            ref={back}
            variant="primary"
            data-control="shuffle-done"
            style={styles.action}
            onClick={onDone}
          >
            Back to library
            <Kbd>esc</Kbd>
          </Button>
        </div>
      </div>
    </div>
  );
}

const fadeIn = stylex.keyframes({ from: { opacity: 0 }, to: { opacity: 1 } });

const styles = stylex.create({
  view: {
    display: "grid",
    gridTemplateRows: "auto minmax(0, 1fr)",
    height: "100%",
    paddingInline: space.s2,
    paddingBottom: space.s2,
    boxSizing: "border-box",
    fontFamily: font.body,
  },
  header: {
    display: "flex",
    alignItems: "center",
    gap: space.s4,
    height: "48px",
    paddingInline: space.s3,
  },
  heading: {
    flexGrow: 1,
    display: "flex",
    alignItems: "baseline",
    gap: space.s2,
    margin: 0,
    fontFamily: font.display,
    fontSize: text.lg,
    fontWeight: 600,
    color: color.inkStrong,
  },
  scope: { fontWeight: 400, color: color.muted },
  position: {
    fontFamily: font.mono,
    fontSize: text.sm,
    color: color.muted,
    fontVariantNumeric: "tabular-nums",
  },
  done: {
    height: "28px",
    paddingInline: space.s2,
    gap: "6px",
    fontSize: text.sm,
    color: { default: color.muted, ":hover": color.ink },
  },
  body: {
    display: "grid",
    gridTemplateRows: "minmax(0, 1fr) auto",
    minHeight: 0,
    outline: "none",
  },
  ground: {
    position: "relative",
    minHeight: 0,
    overflow: "hidden",
    borderRadius: radius.tile,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    backgroundColor: itemColor.stage,
    backgroundImage: `radial-gradient(circle, ${itemColor.stageDot} 1px, transparent 1.2px)`,
    backgroundSize: "18px 18px",
  },
  stage: {
    position: "absolute",
    inset: 0,
    display: "grid",
    placeItems: "center",
    paddingBlock: space.s10,
    paddingInline: space.s10,
    animationName: fadeIn,
    animationDuration: motion.reveal,
    animationTimingFunction: motion.enter,
  },
  page: {
    boxSizing: "border-box",
    width: "min(560px, 100%)",
    maxHeight: "100%",
    overflow: "hidden",
    paddingBlock: space.s10,
    paddingInline: space.s12,
    borderRadius: radius.tile,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    backgroundColor: color.surface,
  },
  // Words that run past the page fade out rather than stop at a hard edge.
  clipped: {
    // oxlint-disable-next-line inkling/no-color-literals -- a mask reads only alpha; black is fully shown, not a colour.
    maskImage: "linear-gradient(to bottom, black calc(100% - 96px), transparent)",
  },
  paragraph: {
    marginTop: 0,
    marginBottom: { default: space.s4, ":last-child": 0 },
    fontFamily: font.writing,
    fontSize: text.xl,
    fontWeight: 400,
    lineHeight: 1.6,
    color: color.ink,
    overflowWrap: "anywhere",
  },
  fade: {
    animationName: fadeIn,
    animationDuration: motion.reveal,
    animationTimingFunction: motion.enter,
  },
  footer: {
    display: "flex",
    alignItems: "center",
    flexWrap: "wrap",
    gap: space.s4,
    paddingTop: space.s4,
    paddingInline: space.s3,
    paddingBottom: space.s2,
  },
  words: { flexGrow: 1, flexBasis: "320px", minWidth: 0 },
  title: {
    margin: 0,
    overflow: "hidden",
    fontFamily: font.display,
    fontSize: text.xl,
    fontWeight: 600,
    lineHeight: 1.3,
    color: color.inkStrong,
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
  },
  meta: {
    marginTop: space.s1,
    marginBottom: 0,
    overflow: "hidden",
    fontSize: text.md,
    color: color.muted,
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
  },
  actions: { display: "flex", alignItems: "center", gap: space.s2, flexShrink: 0 },
  action: { gap: space.s2 },
  divider: {
    width: "1px",
    height: "20px",
    marginInline: space.s1,
    backgroundColor: color.border,
  },
  closingGround: { display: "grid", placeItems: "center" },
  closing: {
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
    gap: space.s6,
    padding: space.s8,
    textAlign: "center",
  },
  closingTitle: {
    margin: 0,
    fontFamily: font.display,
    fontSize: text.xxl,
    fontWeight: 600,
    color: color.inkStrong,
  },
  closingActions: { display: "flex", alignItems: "center", gap: space.s2 },
});
