import type { Space } from "inkling-library-core";
import * as stylex from "@stylexjs/stylex";
import { type ImgHTMLAttributes, memo } from "react";
import { color, spaceColor } from "inkling-ui/tokens.stylex";

const SMART_STRIP_CUTS = [1, 2, 3] as const;

function thumbsEqual(a: readonly string[], b: readonly string[], limit: number): boolean {
  if (a === b) return true;
  const lenA = Math.min(a.length, limit);
  const lenB = Math.min(b.length, limit);
  if (lenA !== lenB) return false;
  for (let i = 0; i < lenA; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

type SpaceCoverProps = {
  space: Pick<Space, "kind" | "color">;
  thumbs: readonly string[];
  style?: stylex.StyleXStyles;
  /** Grows or shrinks to a new size over the sidebar's layout glide. */
  glide?: string;
};

/**
 * A Space's picture in its color, drawn by kind: a Regular Space's newest picture in a dashed
 * outline, a slot you file into; a Smart Space's two latest matches split by a diagonal seam.
 */
export const SpaceCover = memo(
  function SpaceCover({ space, thumbs, style, glide }: SpaceCoverProps) {
    if (space.kind === "regular")
      return (
        <span
          aria-hidden="true"
          data-glide-scale={glide}
          {...stylex.props(styles.slot, tints[space.color], style)}
        >
          {thumbs[0] && (
            <img
              key={thumbs[0]}
              src={thumbs[0]}
              alt=""
              {...thumbProps}
              {...stylex.props(styles.inner)}
            />
          )}
        </span>
      );
    return (
      <span
        aria-hidden="true"
        data-glide-scale={glide}
        {...stylex.props(styles.split, tints[space.color], style)}
      >
        {thumbs[0] && (
          <img
            key={thumbs[0]}
            src={thumbs[0]}
            alt=""
            {...thumbProps}
            {...stylex.props(styles.half, styles.upper)}
          />
        )}
        {thumbs[1] && (
          <img
            key={thumbs[1]}
            src={thumbs[1]}
            alt=""
            {...thumbProps}
            {...stylex.props(styles.half, styles.lower)}
          />
        )}
        {/* Dashed while it has no picture to show, as before a Smart Space is first opened. */}
        <span {...stylex.props(styles.seam, thumbs.length === 0 && styles.seamDashed)} />
      </span>
    );
  },
  (prev, next) =>
    prev.space.kind === next.space.kind &&
    prev.space.color === next.space.color &&
    prev.glide === next.glide &&
    prev.style === next.style &&
    thumbsEqual(prev.thumbs, next.thumbs, prev.space.kind === "regular" ? 1 : 2),
);

type SpaceStripProps = {
  space: Pick<Space, "kind" | "color">;
  thumbs: readonly string[];
};

/**
 * The Strip look's four newest pictures, marked the same way: a Regular Space's share a dashed
 * outline; a Smart Space keeps four slots cut by slanted seams, dashed past its last known match.
 */
export const SpaceStrip = memo(
  function SpaceStrip({ space, thumbs }: SpaceStripProps) {
    const visibleThumbs = thumbs.length > 4 ? thumbs.slice(0, 4) : thumbs;
    if (space.kind === "regular")
      return (
        <span {...stylex.props(styles.strip, styles.stripSlot, tints[space.color])}>
          {visibleThumbs.map((url) => (
            <img
              key={url}
              src={url}
              alt=""
              {...thumbProps}
              {...stylex.props(styles.stripImage, styles.stripSlotImage)}
            />
          ))}
        </span>
      );
    return (
      <span {...stylex.props(styles.strip, styles.stripSplit, tints[space.color])}>
        {visibleThumbs.map((url, slot) => (
          <span key={url} {...stylex.props(styles.pane, styles.paneAt(slot))}>
            <img src={url} alt="" {...thumbProps} {...stylex.props(styles.paneImage)} />
          </span>
        ))}
        {SMART_STRIP_CUTS.map((slot) => (
          <span
            key={slot}
            {...stylex.props(
              styles.cut,
              styles.cutAt(slot),
              !visibleThumbs[slot - 1] && styles.cutDashed,
            )}
          />
        ))}
      </span>
    );
  },
  (prev, next) =>
    prev.space.kind === next.space.kind &&
    prev.space.color === next.space.color &&
    thumbsEqual(prev.thumbs, next.thumbs, 4),
);

/** The same mark without pictures, for a line of text: a dashed square or a split one. */
export const SpaceSwatch = memo(
  function SpaceSwatch({ space }: { space: Pick<Space, "kind" | "color"> }) {
    return (
      <span
        aria-hidden="true"
        {...stylex.props(
          styles.swatch,
          space.kind === "regular" ? styles.swatchSlot : styles.swatchSplit,
          tints[space.color],
        )}
      >
        {space.kind === "smart" && <span {...stylex.props(styles.seam, styles.swatchSeam)} />}
      </span>
    );
  },
  (prev, next) =>
    prev.space.kind === next.space.kind && prev.space.color === next.space.color,
);

const thumbProps = {
  draggable: false,
  loading: "lazy",
  decoding: "async",
  // A remembered thumbnail may belong to an item deleted since; the empty slot shows instead.
  onError: (event) => (event.currentTarget.style.visibility = "hidden"),
} satisfies ImgHTMLAttributes<HTMLImageElement>;

const tints = stylex.create({
  orange: { color: spaceColor.orange },
  green: { color: spaceColor.green },
  blue: { color: spaceColor.blue },
  pink: { color: spaceColor.pink },
  purple: { color: spaceColor.purple },
  yellow: { color: spaceColor.yellow },
});

const styles = stylex.create({
  // Border-box: the dashes sit inside the same 24px as a Smart cover.
  slot: {
    position: "relative",
    boxSizing: "border-box",
    display: "block",
    width: "24px",
    height: "24px",
    flexShrink: 0,
    borderWidth: "1.5px",
    borderStyle: "dashed",
    borderColor: "currentColor",
    borderRadius: "7px",
    pointerEvents: "none",
  },
  // Fills the outline, a 1px gap short of its dashes so they stay readable over any picture.
  // Pinned to the outline: sized as a grid or flex item, a tall picture overflowed its height.
  inner: {
    position: "absolute",
    inset: "1px",
    display: "block",
    width: "calc(100% - 2px)",
    height: "calc(100% - 2px)",
    borderRadius: "4.5px",
    objectFit: "cover",
  },
  split: {
    position: "relative",
    display: "block",
    width: "24px",
    height: "24px",
    flexShrink: 0,
    overflow: "hidden",
    borderRadius: "6px",
    backgroundColor: color.raised,
    boxShadow: `inset 0 0 0 1px ${color.border}`,
    pointerEvents: "none",
  },
  half: {
    position: "absolute",
    inset: 0,
    display: "block",
    width: "100%",
    height: "100%",
    objectFit: "cover",
  },
  upper: { clipPath: "polygon(0 0, 100% 0, 0 100%)" },
  lower: { clipPath: "polygon(100% 0, 100% 100%, 0 100%)" },
  // Corner to corner: the diagonal of a square is about 1.42 of its side.
  seam: {
    position: "absolute",
    left: "50%",
    top: "50%",
    width: "150%",
    height: "2px",
    backgroundColor: "currentColor",
    transform: "translate(-50%, -50%) rotate(-45deg)",
  },
  seamDashed: {
    backgroundColor: "transparent",
    backgroundImage: "repeating-linear-gradient(to right, currentColor 0 3px, transparent 3px 5px)",
  },
  strip: { position: "relative", display: "flex", width: "100%", height: "100%" },
  stripSlot: {
    boxSizing: "border-box",
    gap: "2px",
    padding: "2px",
    borderWidth: "1.5px",
    borderStyle: "dashed",
    borderColor: "currentColor",
    borderRadius: "9px",
  },
  stripSplit: { overflow: "hidden", borderRadius: "7px", backgroundColor: color.raised },
  stripImage: { display: "block", flexGrow: 1, flexBasis: 0, minWidth: 0, objectFit: "cover" },
  stripSlotImage: { borderRadius: "4px" },
  // Each picture is cut to the same slant as the seams, so they meet on the seam, not under it.
  // The end panes run past the strip's edges, which its rounded overflow trims straight.
  pane: {
    position: "absolute",
    top: 0,
    bottom: 0,
    overflow: "hidden",
    transform: "skewX(-16deg)",
  },
  paneAt: (slot: number) => ({
    left: slot === 0 ? "-10px" : `${slot * 25}%`,
    right: slot === 3 ? "-10px" : `${(3 - slot) * 25}%`,
  }),
  // Skewed back so the picture is upright; the overhang covers the slant up to a 70px strip.
  paneImage: {
    position: "absolute",
    top: 0,
    left: "-10px",
    display: "block",
    width: "calc(100% + 20px)",
    height: "100%",
    objectFit: "cover",
    transform: "skewX(16deg)",
  },
  // Taller than the strip, so the slant runs off both edges.
  cut: {
    position: "absolute",
    top: "-6px",
    bottom: "-6px",
    width: "3px",
    backgroundColor: "currentColor",
    transform: "skewX(-16deg)",
  },
  cutAt: (slot: number) => ({ left: `calc(${slot * 25}% - 1.5px)` }),
  cutDashed: {
    width: "2px",
    backgroundColor: "transparent",
    backgroundImage:
      "repeating-linear-gradient(to bottom, currentColor 0 3px, transparent 3px 5px)",
  },
  swatch: {
    position: "relative",
    display: "inline-block",
    width: "12px",
    height: "12px",
    flexShrink: 0,
    overflow: "hidden",
    borderRadius: "3px",
    borderWidth: "1.5px",
    borderColor: "currentColor",
  },
  swatchSlot: { borderStyle: "dashed" },
  swatchSplit: { borderStyle: "solid" },
  swatchSeam: { height: "1.5px" },
});
