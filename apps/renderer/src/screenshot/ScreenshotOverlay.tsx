import {
  isDrag,
  type Point,
  type ScreenshotChoice,
  type Size,
  regionBetween,
  regionPixels,
  releaseChoice,
} from "@inkling/contracts/screenshot";
import { Kbd } from "@inkling/ui";
import { Icon, MonitorIcon } from "@inkling/ui/icons";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import * as stylex from "@stylexjs/stylex";
import { type PointerEvent, useEffect, useEffectEvent, useRef, useState } from "react";

// The size label sits this far beyond the corner being dragged, and needs about this much room.
const labelOffset = 12;
const labelRoom = { width: 112, height: 28 };

/** Where the size label goes: beyond the dragged corner, flipped back inside the display's edges. */
function labelPlacement(from: Point, to: Point, view: Size) {
  const side = (forward: boolean, at: number, room: number, max: number) => {
    if (forward && at + labelOffset + room > max) return false;
    if (!forward && at - labelOffset - room < 0) return true;
    return forward;
  };
  const right = side(to.x >= from.x, to.x, labelRoom.width, view.width);
  const down = side(to.y >= from.y, to.y, labelRoom.height, view.height);
  return {
    x: right ? to.x + labelOffset : to.x - labelOffset,
    y: down ? to.y + labelOffset : to.y - labelOffset,
    right,
    down,
  };
}

/**
 * One display's frozen screen. A drag picks a region and saves it on release or Enter; a click
 * saves nothing. Only Space or the Whole screen button take the whole display, and Escape
 * cancels. Nothing moves until the pointer does.
 */
export function ScreenshotOverlay({
  source,
  ready,
  choose,
}: {
  source: string;
  ready: () => void;
  choose: (choice: ScreenshotChoice) => void;
}) {
  const [frame, setFrame] = useState<Size | null>(null);
  const [start, setStart] = useState<Point | null>(null);
  const [end, setEnd] = useState<Point | null>(null);
  const done = useRef(false);
  const finish = (choice: ScreenshotChoice) => {
    if (done.current) return;
    done.current = true;
    choose(choice);
  };

  // Enter saves the region being dragged and does nothing without one.
  const onKey = useEffectEvent((event: KeyboardEvent) => {
    const dragged = start && end ? releaseChoice(start, end) : null;
    if (event.key === "Escape") finish({ kind: "cancel" });
    else if (event.key === " ") finish({ kind: "screen" });
    else if (event.key === "Enter" && dragged) finish(dragged);
    else return;
    event.preventDefault();
  });
  useEffect(() => {
    const listener = (event: KeyboardEvent) => onKey(event);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

  const point = (event: PointerEvent) => ({ x: event.clientX, y: event.clientY });
  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || done.current) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    setStart(point(event));
    setEnd(point(event));
  };
  const onPointerMove = (event: PointerEvent) => {
    if (start) setEnd(point(event));
  };
  // A click or a sliver leaves the overlay as it was, ready for a real drag.
  const release = (choice: ScreenshotChoice | null) => {
    setStart(null);
    setEnd(null);
    if (choice) finish(choice);
  };
  const onPointerUp = (event: PointerEvent) => {
    if (start) release(releaseChoice(start, point(event)));
  };

  const view = { width: window.innerWidth, height: window.innerHeight };
  const dragged = start && end ? regionBetween(start, end) : null;
  const shown = dragged && isDrag(dragged) ? dragged : null;
  const pixels = shown && frame ? regionPixels(shown, view, frame) : null;
  const label = start && end && labelPlacement(start, end, view);

  return (
    <div
      {...stylex.props(styles.surface)}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={() => release(null)}
    >
      <img
        src={source}
        alt=""
        draggable={false}
        // Main shows the window once this has decoded; a hidden window gets no animation frames.
        onLoad={(event) => {
          const { naturalWidth: width, naturalHeight: height } = event.currentTarget;
          setFrame({ width, height });
          void event.currentTarget
            .decode()
            .catch(() => {})
            .then(ready);
        }}
        {...stylex.props(styles.frame)}
      />
      {shown ? (
        <>
          <div {...stylex.props(styles.region(shown.x, shown.y, shown.width, shown.height))} />
          {pixels && label && (
            <div
              {...stylex.props(
                styles.size(label.x, label.y),
                !label.right && styles.sizeLeft,
                !label.down && styles.sizeUp,
                !label.right && !label.down && styles.sizeLeftUp,
              )}
            >
              {pixels.width} × {pixels.height}
            </div>
          )}
        </>
      ) : (
        <div {...stylex.props(styles.veil)} />
      )}
      {!start && (
        <div
          role="dialog"
          aria-label="Take a screenshot"
          onPointerDown={(event) => event.stopPropagation()}
          {...stylex.props(styles.toolbar)}
        >
          <span {...stylex.props(styles.prompt)}>Drag to capture an area</span>
          <span aria-hidden {...stylex.props(styles.divider)} />
          <button
            type="button"
            data-control="screenshot-save"
            {...stylex.props(styles.action, styles.wholeScreen)}
            onClick={() => finish({ kind: "screen" })}
          >
            <Icon icon={MonitorIcon} size={16} />
            Whole screen <Kbd>Space</Kbd>
          </button>
          <button
            type="button"
            data-control="screenshot-cancel"
            {...stylex.props(styles.action, styles.cancel)}
            onClick={() => finish({ kind: "cancel" })}
          >
            Cancel <Kbd>Esc</Kbd>
          </button>
        </div>
      )}
    </div>
  );
}

const styles = stylex.create({
  surface: {
    position: "fixed",
    inset: 0,
    overflow: "hidden",
    cursor: "crosshair",
    userSelect: "none",
    touchAction: "none",
  },
  frame: {
    position: "absolute",
    inset: 0,
    width: "100%",
    height: "100%",
    display: "block",
    pointerEvents: "none",
  },
  veil: {
    position: "absolute",
    inset: 0,
    backgroundColor: color.captureVeil,
  },
  // The region stays at full brightness; its shadow is the veil everywhere else. A light
  // edge with a dark hairline outside it reads on white and on black alike.
  region: (x: number, y: number, width: number, height: number) => ({
    position: "absolute",
    left: x,
    top: y,
    width,
    height,
    outline: `1px solid ${color.inkStrong}`,
    boxShadow: `0 0 0 2px ${color.window}, 0 0 0 100vmax ${color.captureVeil}`,
  }),
  size: (x: number, y: number) => ({
    position: "absolute",
    left: x,
    top: y,
    paddingBlock: "3px",
    paddingInline: space.s2,
    borderRadius: radius.round,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.glassRim,
    backgroundColor: color.surface,
    boxShadow: `0 2px 8px ${color.shadow}`,
    color: color.inkStrong,
    fontFamily: font.body,
    fontSize: text.sm,
    fontWeight: 500,
    lineHeight: 1.2,
    fontVariantNumeric: "tabular-nums",
    whiteSpace: "nowrap",
    pointerEvents: "none",
  }),
  sizeLeft: { transform: "translateX(-100%)" },
  sizeUp: { transform: "translateY(-100%)" },
  sizeLeftUp: { transform: "translate(-100%, -100%)" },
  // Opaque and lifted, so it never reads as part of the frozen screen under it.
  toolbar: {
    position: "absolute",
    top: space.s6,
    left: "50%",
    transform: "translateX(-50%)",
    display: "flex",
    alignItems: "center",
    gap: space.s1,
    padding: space.s1,
    paddingInlineStart: space.s4,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.glassRim,
    borderRadius: radius.panel,
    backgroundColor: color.surface,
    boxShadow: `inset 0 1px 0 ${color.glassSheen}, 0 2px 6px ${color.shadow}, 0 16px 48px ${color.shadow}`,
    cursor: "default",
  },
  prompt: {
    color: color.ink,
    fontSize: text.md,
    whiteSpace: "nowrap",
  },
  divider: {
    alignSelf: "stretch",
    width: "1px",
    marginBlock: space.s1,
    marginInline: space.s2,
    backgroundColor: color.border,
  },
  action: {
    display: "inline-flex",
    alignItems: "center",
    gap: space.s2,
    height: "32px",
    paddingInline: space.s3,
    borderRadius: radius.control,
    borderWidth: 1,
    borderStyle: "solid",
    fontFamily: font.body,
    fontSize: text.md,
    whiteSpace: "nowrap",
    cursor: "pointer",
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "2px",
  },
  wholeScreen: {
    borderColor: color.borderStrong,
    backgroundColor: { default: color.raised, ":hover": color.hover },
    color: color.inkStrong,
  },
  cancel: {
    borderColor: "transparent",
    backgroundColor: {
      default: "transparent",
      ":hover": color.overlayHover,
      ":active": color.overlayActive,
    },
    color: { default: color.muted, ":hover": color.ink },
  },
});
