import * as stylex from "@stylexjs/stylex";
import { useId } from "react";
import { downloadColor as d, paintColor as c } from "../tokens.stylex.ts";
import { media, site } from "../landing/site.stylex.ts";

/**
 * A row of options with one cream (or ink) pebble that slides under the picked one, the same
 * chooser the download page uses for installers. Real radio inputs underneath, so arrow keys and
 * screen readers work as they would on any radio group.
 */
export function Choice<K extends string>({
  label,
  options,
  value,
  onChange,
  tone = "night",
}: {
  label: string;
  options: readonly { key: K; label: string }[];
  value: K;
  onChange: (key: K) => void;
  /** `night` sits on a painting, `paper` on the warm page. */
  tone?: "night" | "paper";
}) {
  const name = useId();
  const index = Math.max(
    0,
    options.findIndex((option) => option.key === value),
  );
  const paper = tone === "paper";
  return (
    <div
      role="radiogroup"
      aria-label={label}
      {...stylex.props(s.track, paper && s.paperTrack, s.columns(options.length))}
    >
      <span
        aria-hidden="true"
        {...stylex.props(
          s.slider,
          paper && s.paperSlider,
          s.size(options.length),
          s.slot(index),
        )}
      />
      {options.map((option, i) => (
        <label
          key={option.key}
          {...stylex.props(
            s.label,
            paper && s.paperLabel,
            i === index && (paper ? s.paperChecked : s.checked),
          )}
        >
          <input
            type="radio"
            name={name}
            value={option.key}
            checked={i === index}
            onChange={() => onChange(option.key)}
            {...stylex.props(s.input)}
          />
          {option.label}
        </label>
      ))}
    </div>
  );
}

const small = "@media (max-width: 540px)";

const s = stylex.create({
  track: {
    boxSizing: "border-box",
    position: "relative",
    display: "grid",
    width: "min(320px, 100%)",
    padding: "5px",
    borderRadius: "50px",
    backgroundColor: d.chooser,
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.cream30,
    backdropFilter: "blur(14px)",
  },
  paperTrack: {
    backgroundColor: c.paperDeep,
    borderColor: c.ink12,
    backdropFilter: "none",
  },
  columns: (count: number) => ({ gridTemplateColumns: `repeat(${count}, minmax(0, 1fr))` }),
  slider: {
    position: "absolute",
    top: "5px",
    bottom: "5px",
    left: "5px",
    borderRadius: "110px",
    backgroundColor: c.cream,
    transition: {
      default: "transform .5s cubic-bezier(.77,0,.175,1)",
      [media.reduced]: "none",
    },
  },
  paperSlider: {
    backgroundColor: c.ink,
    boxShadow: `0 6px 16px -8px ${c.shadow60}`,
  },
  size: (count: number) => ({ width: `calc((100% - 10px) / ${count})` }),
  slot: (index: number) => ({ transform: `translateX(${index * 100}%)` }),
  label: {
    position: "relative",
    display: "grid",
    placeItems: "center",
    minHeight: "44px",
    paddingInline: "12px",
    borderRadius: "99px",
    color: c.cream,
    fontFamily: site.sans,
    fontWeight: 600,
    fontSize: { default: "14px", [small]: "13px" },
    whiteSpace: "nowrap",
    cursor: "pointer",
    transition: { default: "color .18s .12s", [media.reduced]: "none" },
    outline: { default: null, ":has(:focus-visible)": `2px solid ${c.peach}` },
    outlineOffset: "2px",
  },
  paperLabel: {
    color: c.ink64,
    outline: { default: null, ":has(:focus-visible)": `2px solid ${c.copper}` },
  },
  checked: { color: c.ink },
  paperChecked: { color: c.cream },
  input: {
    position: "absolute",
    inset: 0,
    width: "100%",
    height: "100%",
    margin: 0,
    opacity: 0,
    cursor: "pointer",
  },
});
