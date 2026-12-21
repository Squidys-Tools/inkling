import * as stylex from "@stylexjs/stylex";
import { color, motion, radius } from "@inkling/ui/tokens.stylex";
import {
  type PointerEvent,
  type ReactNode,
  type Ref,
  type UIEvent,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { scrollAreaMarker, scrollTrackMarker } from "../markers.stylex.ts";

const FADE = 28;
const MIN_THUMB = 28;
const LINGER = 900;

/** Writes the edge fades and the thumb for the current scroll; true while content overflows. */
function paint(
  node: HTMLElement | null,
  bar: HTMLElement | null,
  pill: HTMLElement | null,
  endFade?: number,
) {
  if (!node) return false;
  const { scrollTop, scrollHeight, clientHeight } = node;
  const max = Math.max(0, scrollHeight - clientHeight);
  const top = Math.min(FADE, scrollTop);
  // A long end fade is kept to an eighth of the viewport, so a short one still shows its words.
  const end = endFade === undefined ? FADE : Math.min(endFade, clientHeight / 8);
  const bottom = Math.min(end, max - scrollTop);
  node.style.maskImage = `linear-gradient(to bottom, transparent, black ${top}px, black calc(100% - ${bottom}px), transparent)`;
  if (max <= 0.5) return false;
  if (bar && pill) {
    const length = bar.clientHeight;
    const size = Math.max(MIN_THUMB, (length * clientHeight) / scrollHeight);
    pill.style.height = `${size}px`;
    pill.style.transform = `translate3d(0, ${(length - size) * (scrollTop / max)}px, 0)`;
  }
  return true;
}

/**
 * Native vertical scrolling with a thin overlay scrollbar that shows while
 * scrolling or under the pointer, and edges that fade only where more is hidden.
 * Thumb and fades are written to the DOM, so scrolling never re-renders.
 */
export function ScrollArea({
  children,
  viewportRef,
  onScroll,
  style,
  viewportStyle,
  trackStyle,
  endFade,
  label,
}: {
  children: ReactNode;
  viewportRef?: Ref<HTMLDivElement>;
  onScroll?: (event: UIEvent<HTMLDivElement>) => void;
  style?: stylex.StyleXStyles;
  viewportStyle?: stylex.StyleXStyles;
  trackStyle?: stylex.StyleXStyles;
  /** The bottom fade's length, where the content reads on past it; the top's stays short. */
  endFade?: number;
  /** Names the viewport and lets it take focus, so the keyboard scrolls it. */
  label?: string;
}) {
  const viewport = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const track = useRef<HTMLDivElement>(null);
  const thumb = useRef<HTMLDivElement>(null);
  const linger = useRef<number | undefined>(undefined);
  const drag = useRef<{ startY: number; startTop: number; ratio: number } | null>(null);
  const [overflowing, setOverflowing] = useState(false);
  const [scrolling, setScrolling] = useState(false);
  const [dragging, setDragging] = useState(false);
  useImperativeHandle(viewportRef, () => viewport.current as HTMLDivElement);

  const sync = () => setOverflowing(paint(viewport.current, track.current, thumb.current, endFade));

  useLayoutEffect(() => {
    const repaint = () =>
      setOverflowing(paint(viewport.current, track.current, thumb.current, endFade));
    repaint();
    const observer = new ResizeObserver(repaint);
    if (viewport.current) observer.observe(viewport.current);
    if (content.current) observer.observe(content.current);
    return () => observer.disconnect();
  }, [endFade]);

  useEffect(() => () => window.clearTimeout(linger.current), []);

  const wake = () => {
    setScrolling(true);
    window.clearTimeout(linger.current);
    linger.current = window.setTimeout(() => setScrolling(false), LINGER);
  };

  const onThumbDown = (event: PointerEvent<HTMLDivElement>) => {
    const node = viewport.current;
    const bar = track.current;
    const pill = thumb.current;
    if (!node || !bar || !pill || event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.setPointerCapture(event.pointerId);
    const travel = Math.max(1, bar.clientHeight - pill.offsetHeight);
    drag.current = {
      startY: event.clientY,
      startTop: node.scrollTop,
      ratio: (node.scrollHeight - node.clientHeight) / travel,
    };
    setDragging(true);
  };
  const onThumbMove = (event: PointerEvent<HTMLDivElement>) => {
    const node = viewport.current;
    if (!drag.current || !node) return;
    node.scrollTop =
      drag.current.startTop + (event.clientY - drag.current.startY) * drag.current.ratio;
  };
  const onThumbUp = (event: PointerEvent<HTMLDivElement>) => {
    if (!drag.current) return;
    drag.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId))
      event.currentTarget.releasePointerCapture(event.pointerId);
    setDragging(false);
    wake();
  };
  // Pressing the track beside the thumb pages toward the pointer.
  const onTrackDown = (event: PointerEvent<HTMLDivElement>) => {
    const node = viewport.current;
    const pill = thumb.current;
    if (!node || !pill || event.button !== 0 || event.target !== event.currentTarget) return;
    const above = event.clientY < pill.getBoundingClientRect().top;
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    node.scrollBy({
      top: node.clientHeight * 0.9 * (above ? -1 : 1),
      behavior: reduce ? "auto" : "smooth",
    });
  };

  const awake = scrolling || dragging;
  return (
    <div {...stylex.props(styles.root, style)}>
      <div
        ref={viewport}
        tabIndex={label ? 0 : undefined}
        role={label ? "region" : undefined}
        aria-label={label}
        onScroll={(event) => {
          sync();
          wake();
          onScroll?.(event);
        }}
        {...stylex.props(styles.viewport, scrollAreaMarker, viewportStyle)}
      >
        <div ref={content}>{children}</div>
      </div>
      <div
        ref={track}
        aria-hidden="true"
        onPointerDown={onTrackDown}
        {...stylex.props(
          styles.track,
          scrollTrackMarker,
          awake && styles.trackAwake,
          !overflowing && styles.trackUnused,
          trackStyle,
        )}
      >
        <div
          ref={thumb}
          onPointerDown={onThumbDown}
          onPointerMove={onThumbMove}
          onPointerUp={onThumbUp}
          onPointerCancel={onThumbUp}
          {...stylex.props(styles.thumb)}
        >
          <span {...stylex.props(styles.pill, dragging && styles.pillHot)} />
        </div>
      </div>
    </div>
  );
}

const styles = stylex.create({
  root: {
    position: "relative",
    height: "100%",
    minHeight: 0,
    overflow: "hidden",
  },
  viewport: {
    height: "100%",
    overflowX: "hidden",
    overflowY: "auto",
    // Matches FADE, so a focused control or caret scrolled into view stays clear of the fade.
    scrollPaddingBlock: "28px",
    scrollbarWidth: "none",
    "::-webkit-scrollbar": { display: "none" },
  },
  // A generous, invisible hit area around the thin pill.
  track: {
    position: "absolute",
    top: "3px",
    right: "1px",
    bottom: "3px",
    zIndex: 1,
    width: "11px",
    touchAction: "none",
    // Woken by its own viewport or itself under the pointer, not by an outer ScrollArea's.
    opacity: {
      default: 0,
      ":hover": 1,
      [stylex.when.siblingBefore(":hover", scrollAreaMarker)]: 1,
    },
    pointerEvents: {
      default: "none",
      ":hover": "auto",
      [stylex.when.siblingBefore(":hover", scrollAreaMarker)]: "auto",
    },
    // Appears quickly, lingers on the way out.
    transitionProperty: "opacity",
    transitionDuration: {
      default: `calc(${motion.micro} * 3.2)`,
      ":hover": motion.micro,
      [stylex.when.siblingBefore(":hover", scrollAreaMarker)]: motion.micro,
    },
    transitionTimingFunction: motion.standard,
  },
  trackAwake: { opacity: 1, pointerEvents: "auto", transitionDuration: motion.micro },
  trackUnused: { visibility: "hidden" },
  thumb: {
    position: "absolute",
    top: 0,
    left: 0,
    width: "100%",
    willChange: "transform",
  },
  pill: {
    position: "absolute",
    top: 0,
    bottom: 0,
    right: { default: "3px", [stylex.when.ancestor(":hover", scrollTrackMarker)]: "2px" },
    width: { default: "5px", [stylex.when.ancestor(":hover", scrollTrackMarker)]: "7px" },
    borderRadius: radius.round,
    backgroundColor: {
      default: color.scrollThumb,
      [stylex.when.ancestor(":hover", scrollTrackMarker)]: color.scrollThumbHot,
    },
    transitionProperty: "width, right, background-color",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.standard,
  },
  pillHot: {
    right: "2px",
    width: "7px",
    backgroundColor: color.scrollThumbHot,
  },
});
