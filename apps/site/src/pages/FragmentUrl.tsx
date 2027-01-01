import * as stylex from "@stylexjs/stylex";
import { paintColor as c } from "../tokens.stylex.ts";
import { media, site } from "../landing/site.stylex.ts";

/**
 * A shared Pile's or Trail's link taken apart: what the browser asks our server for, and the key after the
 * `#` that browsers never send. Drawn as a line of type with a rule under each half.
 */
export function FragmentUrl({ slug = "kyoto-spring", fragment = "r7Fq2mXv9LkT" }) {
  return (
    <figure {...stylex.props(s.figure)}>
      <div {...stylex.props(s.line)}>
        <span {...stylex.props(s.part)}>
          <code {...stylex.props(s.code)}>
            app.getinkling.dev/s/<b {...stylex.props(s.slug)}>{slug}</b>
          </code>
          <span aria-hidden="true" {...stylex.props(s.rule)} />
          <span {...stylex.props(s.label)}>Sent to our server</span>
        </span>
        <span {...stylex.props(s.part, s.keyPart)}>
          <code {...stylex.props(s.code)}>
            <span {...stylex.props(s.hash)}>#</span>
            {fragment}
          </code>
          <span aria-hidden="true" {...stylex.props(s.rule, s.keyRule)} />
          <span {...stylex.props(s.label, s.keyLabel)}>Stays in the browser</span>
        </span>
      </div>
      <figcaption {...stylex.props(s.caption)}>
        The slug finds what you shared. The key after the # opens it, and only the browser ever sees
        it.
      </figcaption>
    </figure>
  );
}

const s = stylex.create({
  figure: {
    marginTop: "6px",
    marginBottom: 0,
    marginInline: 0,
    paddingBlock: { default: "26px", [media.phone]: "20px" },
    paddingInline: { default: "28px", [media.phone]: "18px" },
    maxWidth: "640px",
    boxSizing: "border-box",
    borderRadius: "16px",
    backgroundColor: c.cream,
    boxShadow: `0 0 0 1px ${c.ink12}`,
  },
  line: { display: "flex", flexWrap: "wrap", alignItems: "flex-start", rowGap: "18px" },
  part: { display: "flex", flexDirection: "column", gap: "10px", minWidth: 0 },
  keyPart: { flex: "1 1 auto" },
  code: {
    fontFamily: site.mono,
    fontSize: "clamp(14px, 1.6vw, 18px)",
    color: c.ink,
    overflowWrap: "anywhere",
  },
  slug: { fontWeight: 400, color: c.cobalt },
  hash: { color: c.copper },
  rule: {
    display: "block",
    height: "1.5px",
    marginRight: "6px",
    backgroundColor: c.ink22,
    borderRadius: "2px",
  },
  keyRule: { backgroundColor: c.copper, marginRight: 0 },
  label: {
    fontFamily: site.mono,
    fontSize: "11px",
    letterSpacing: "0.12em",
    textTransform: "uppercase",
    color: c.ink64,
  },
  keyLabel: { color: c.copper },
  caption: {
    marginTop: "20px",
    fontSize: "14.5px",
    lineHeight: 1.5,
    color: c.ink64,
  },
});
