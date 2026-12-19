import type { LibraryCard } from "@inkling/contracts";
import type { ControlId } from "@inkling/contracts/controls";
import { Button, Kbd } from "@inkling/ui";
import { color, font, itemColor, motion, radius, space, text } from "@inkling/ui/tokens.stylex";
import * as stylex from "@stylexjs/stylex";
import { useHotkeys } from "@tanstack/react-hotkeys";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { type ReactNode, type Ref, useEffect, useRef } from "react";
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
import { modal } from "../shell/commands.ts";
import { endShuffle, startShuffle, stepShuffle, useShuffleSession } from "./session.ts";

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
        <Button
          aria-label="Done"
          title="Done (Esc)"
          data-control="shuffle-done"
          style={styles.done}
          onClick={done}
        >
          Done <Kbd>esc</Kbd>
        </Button>
      </header>
      {card ? (
        <Current key={card.id} card={card} next={cards?.[index + 1]} />
      ) : cards ? (
        <Closing
          seen={cards.length}
          inSpace={spaceId !== null}
          error={stale ? null : current.error}
          onAgain={() => void startShuffle(spaceId)}
        />
      ) : (
        <div {...stylex.props(styles.ground)} />
      )}
    </section>
  );
}

function Current({ card, next }: { card: LibraryCard; next: LibraryCard | undefined }) {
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
  // The next item's record is ready before Keep, so it can appear at once.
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
      { x: rect.left, y: rect.top },
      "Add to a Space",
    );
    if (chosen) await setInSpace(chosen, card.id, !memberOf.includes(chosen));
    region.current?.focus({ preventScroll: true });
  };
  const archive = async () => {
    if (await setArchived(card.id, true)) stepShuffle();
  };
  const open = () => void navigate({ to: "/item/$id", params: { id: card.id } });

  const keep = () => !keysElsewhere() && stepShuffle();
  const file = () => !keysElsewhere() && void chooseSpace();
  const discard = () => !keysElsewhere() && void archive();
  useHotkeys(
    [
      { hotkey: "ArrowRight", callback: keep },
      { hotkey: "K", callback: keep },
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

  return (
    <div ref={region} tabIndex={-1} {...stylex.props(styles.body)}>
      <div {...stylex.props(styles.ground)}>
        {item && (
          <div {...stylex.props(styles.stage)}>
            <Stage item={item} pdfOpen={false} onClosePdf={() => {}} />
          </div>
        )}
      </div>
      <footer {...stylex.props(styles.footer, styles.fade)}>
        <div {...stylex.props(styles.words)}>
          <h2 {...stylex.props(styles.title)}>{shown.title}</h2>
          <p {...stylex.props(styles.meta)}>{meta}</p>
        </div>
        <div {...stylex.props(styles.actions)}>
          {regularSpaces.length > 0 && (
            <Action
              ref={spaceButton}
              control="shuffle-space"
              label="Add to Space"
              keys="S"
              onClick={() => void chooseSpace()}
            />
          )}
          <Action
            control="shuffle-archive"
            label="Archive"
            keys="A"
            onClick={() => void archive()}
          />
          <Action control="shuffle-open" label="Open" keys="↵" onClick={open} />
          <Action control="shuffle-keep" label="Keep" keys="→" primary onClick={stepShuffle} />
        </div>
      </footer>
    </div>
  );
}

function Action({
  ref,
  control,
  label,
  keys,
  primary = false,
  onClick,
}: {
  ref?: Ref<HTMLButtonElement>;
  control: ControlId;
  label: string;
  keys: ReactNode;
  primary?: boolean;
  onClick: () => void;
}) {
  return (
    <Button
      ref={ref}
      variant={primary ? "primary" : "outline"}
      data-control={control}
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
}: {
  seen: number;
  inSpace: boolean;
  error: string | null;
  onAgain: () => void;
}) {
  const again = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    again.current?.focus({ preventScroll: true });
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
        {!empty && (
          <>
            <p {...stylex.props(styles.closingLine)}>Back to your library.</p>
            <Button
              ref={again}
              variant="primary"
              data-control="shuffle-again"
              style={styles.again}
              onClick={onAgain}
            >
              Shuffle again
            </Button>
          </>
        )}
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
  closingGround: { display: "grid", placeItems: "center" },
  closing: {
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
    gap: space.s2,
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
  closingLine: { margin: 0, fontSize: text.lg, color: color.muted },
  again: { marginTop: space.s4 },
});
