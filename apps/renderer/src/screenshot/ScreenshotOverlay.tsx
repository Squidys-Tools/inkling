import {
  isDrag,
  type Point,
  type Region,
  type ScreenshotChoice,
  type Size,
  regionBetween,
  regionPixels,
} from "@inkling/contracts/screenshot";
import { Glass, Kbd } from "@inkling/ui";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import * as stylex from "@stylexjs/stylex";
import { type PointerEvent, useEffect, useEffectEvent, useRef, useState } from "react";

/**
 * One display's frozen screen. A drag picks a region and saves it on release or Enter; a click
 * or Space takes the whole display; Escape cancels. Nothing moves until the pointer does.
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
  const [region, setRegion] = useState<Region | null>(null);
  const done = useRef(false);
  const finish = (choice: ScreenshotChoice) => {
    if (done.current) return;
    done.current = true;
    choose(choice);
  };

  // Enter saves the region being dragged, or the whole display when there is none.
  const onKey = useEffectEvent((event: KeyboardEvent) => {
    if (event.key === "Escape") finish({ kind: "cancel" });
    else if (event.key === "Enter" && start && region && isDrag(region))
      finish({ kind: "region", region });
    else if (event.key === " " || event.key === "Enter") finish({ kind: "screen" });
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
  };
  const onPointerMove = (event: PointerEvent) => {
    if (start) setRegion(regionBetween(start, point(event)));
  };
  const onPointerUp = (event: PointerEvent) => {
    if (!start) return;
    const dragged = regionBetween(start, point(event));
    setStart(null);
    finish(isDrag(dragged) ? { kind: "region", region: dragged } : { kind: "screen" });
  };

  const shown = region && isDrag(region) ? region : null;
  const pixels =
    shown && frame
      ? regionPixels(shown, { width: window.innerWidth, height: window.innerHeight }, frame)
      : null;
  // The size sits under the region, or inside its top edge when the region reaches the bottom.
  const labelBelow = shown ? shown.y + shown.height + 32 < window.innerHeight : true;

  return (
    <div
      {...stylex.props(styles.surface)}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={() => setStart(null)}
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
          {pixels && (
            <div
              {...stylex.props(
                styles.size(shown.x, labelBelow ? shown.y + shown.height + 8 : shown.y + 8),
                !labelBelow && styles.sizeInside,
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
        <Glass
          style={styles.hint}
          role="dialog"
          aria-label="Take a screenshot"
          onPointerDown={(event) => event.stopPropagation()}
        >
          <span {...stylex.props(styles.prompt)}>Drag to capture an area</span>
          <button
            type="button"
            data-control="screenshot-save"
            {...stylex.props(styles.action)}
            onClick={() => finish({ kind: "screen" })}
          >
            Whole screen <Kbd>Space</Kbd>
          </button>
          <button
            type="button"
            data-control="screenshot-cancel"
            {...stylex.props(styles.action)}
            onClick={() => finish({ kind: "cancel" })}
          >
            Cancel <Kbd>Esc</Kbd>
          </button>
        </Glass>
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
  // The region stays clear; its shadow is the veil everywhere else.
  region: (x: number, y: number, width: number, height: number) => ({
    position: "absolute",
    left: x,
    top: y,
    width,
    height,
    outline: `1px solid ${color.inkStrong}`,
    boxShadow: `0 0 0 100vmax ${color.captureVeil}`,
  }),
  size: (x: number, y: number) => ({
    position: "absolute",
    left: x,
    top: y,
    paddingBlock: "2px",
    paddingInline: space.s2,
    borderRadius: radius.control,
    backgroundColor: color.glass,
    color: color.inkSoft,
    fontFamily: font.mono,
    fontSize: text.xs,
    fontVariantNumeric: "tabular-nums",
    whiteSpace: "nowrap",
    pointerEvents: "none",
  }),
  sizeInside: {
    marginLeft: space.s2,
  },
  hint: {
    position: "absolute",
    top: space.s6,
    left: "50%",
    transform: "translateX(-50%)",
    display: "flex",
    alignItems: "center",
    gap: space.s1,
    paddingBlock: space.s1,
    paddingInlineStart: space.s4,
    paddingInlineEnd: space.s1,
    cursor: "default",
  },
  prompt: {
    color: color.ink,
    fontSize: text.md,
    marginInlineEnd: space.s2,
    whiteSpace: "nowrap",
  },
  action: {
    display: "inline-flex",
    alignItems: "center",
    gap: space.s2,
    height: "32px",
    paddingInline: space.s3,
    borderRadius: radius.control,
    borderWidth: 0,
    backgroundColor: {
      default: "transparent",
      ":hover": color.overlayHover,
      ":active": color.overlayActive,
    },
    color: { default: color.inkSoft, ":hover": color.inkStrong },
    fontFamily: font.body,
    fontSize: text.md,
    whiteSpace: "nowrap",
    cursor: "pointer",
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
  },
});
