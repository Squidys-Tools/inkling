import * as stylex from "@stylexjs/stylex";
import { paintColor } from "@inkling/ui/tokens.stylex";
import { useState, useId } from "react";
import { site } from "./site.stylex.ts";
import { type } from "./type.ts";

const QUESTIONS = [
  [
    "Is it free?",
    "Yes. inkling is open source under the MIT license, and the whole app is on GitHub.",
  ],
  [
    "Which computers does it run on?",
    "Windows, Debian and Ubuntu (.deb or AppImage), and Apple silicon Macs. The Mac build does not update itself yet.",
  ],
  [
    "Where does my library live?",
    "On your own disk: a SQLite file and a folder with your files. You can export both together.",
  ],
  [
    "Do I need the internet?",
    "Only to fetch links you save, play videos and X posts you open, and check for updates. Search works offline.",
  ],
  [
    "Can I save straight from my browser?",
    "There is a companion extension for Chrome. It is not in the Chrome Web Store yet, so you load it from the repository.",
  ],
  [
    "How finished is it?",
    "It is early. Saving, search, the reader, video cards and Smart Spaces work. Expect rough edges, and please report the ones that bug you.",
  ],
] as const;

function Question({ question, answer }: { question: string; answer: string }) {
  const id = useId();
  const [expanded, set] = useState(false);
  return (
    <article {...stylex.props(styles.card, stylex.defaultMarker())}>
      <button
        aria-controls={id}
        aria-expanded={expanded}
        type="button"
        onClick={() => set(!expanded)}
        {...stylex.props(styles.trigger, expanded && styles.tight)}
      >
        {question}
        <span aria-hidden="true" {...stylex.props(styles.sign, expanded && styles.cross)}>
          <svg viewBox="0 0 16 16" width="16" height="16" {...stylex.props(styles.spin)}>
            <path d="M1 8h14M8 1v14" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
          </svg>
        </span>
      </button>
      <div id={id} aria-hidden={!expanded} {...stylex.props(styles.panel, expanded && styles.open)}>
        <p {...stylex.props(styles.copy)}>{answer}</p>
      </div>
    </article>
  );
}
export function Faq() {
  return (
    <section aria-labelledby="faq-title" id="questions" {...stylex.props(styles.section)}>
      <header {...stylex.props(styles.header)}>
        <h2 id="faq-title" {...stylex.props(type.display, styles.title)}>
          Fair <em {...stylex.props(type.accent)}>questions.</em>
        </h2>
        <p {...stylex.props(styles.intro)}>
          The short answers. For anything else, open an issue on GitHub.
        </p>
      </header>
      <hr {...stylex.props(styles.divider)} />
      <div {...stylex.props(styles.content)}>
        <p {...stylex.props(styles.label)}>Questions</p>
        <div {...stylex.props(styles.list)}>
          {QUESTIONS.map(([question, answer]) => (
            <Question key={question} question={question} answer={answer} />
          ))}
        </div>
      </div>
    </section>
  );
}

const wide = "@media (max-width: 1024px)";
const narrow = "@media (max-width: 767px)";
const columns = "minmax(0, 2fr) minmax(0, 3fr)";

const styles = stylex.create({
  section: {
    boxSizing: "border-box",
    maxWidth: "1312px",
    marginInline: "auto",
    paddingTop: "clamp(32px,5svh,56px)",
    paddingInline: { default: 56, [wide]: 32, [narrow]: 20 },
    paddingBottom: { default: 96, [wide]: 56 },
    color: paintColor.ink,
  },
  header: {
    display: "grid",
    gridTemplateColumns: { default: columns, [narrow]: "minmax(0, 1fr)" },
    gridTemplateAreas: { default: '"text title"', [narrow]: '"title" "text"' },
    columnGap: { default: "56px", [wide]: "32px" },
    rowGap: { default: null, [narrow]: "12px" },
    alignItems: "start",
    marginBottom: { default: "64px", [wide]: "48px", [narrow]: "40px" },
  },
  title: {
    gridArea: "title",
    maxWidth: "15em",
    fontSize: "clamp(40px, 5vw, 72px)",
  },
  intro: {
    gridArea: "text",
    maxWidth: "34ch",
    margin: 0,
    color: paintColor.ink64,
    fontSize: { default: "20px", [wide]: "19px" },
    lineHeight: 1.35,
    textWrap: "balance",
  },
  divider: {
    margin: 0,
    marginBottom: { default: "64px", [wide]: "48px", [narrow]: "40px" },
    borderWidth: 0,
    borderTop: `1px solid ${paintColor.ink12}`,
  },
  content: {
    display: "grid",
    gridTemplateColumns: { default: columns, [narrow]: "minmax(0, 1fr)" },
    columnGap: { default: "56px", [wide]: "32px" },
    rowGap: { default: null, [narrow]: "16px" },
    alignItems: "start",
  },
  label: { margin: 0, color: paintColor.ink64, fontSize: "15px", lineHeight: 1.35 },
  list: { display: "grid", gap: "8px" },
  card: {
    borderRadius: 16,
    overflow: "clip",
    backgroundColor: paintColor.cream,
    boxShadow: `0 0 0 1px ${paintColor.ink12}`,
  },
  trigger: {
    display: "grid",
    gridTemplateColumns: "1fr 16px",
    alignItems: "center",
    columnGap: 24,
    minHeight: 64,
    padding: "16px 24px",
    textAlign: "left",
    width: "100%",
    backgroundColor: "transparent",
    borderWidth: 0,
    fontFamily: site.sans,
    fontSize: 18,
    fontWeight: 600,
    lineHeight: 1.35,
    color: "inherit",
    cursor: "pointer",
    outlineOffset: -3,
    transition: `padding-bottom .7s ${site.ease}`,
  },
  tight: { paddingBottom: 8 },
  sign: { display: "grid", transition: `rotate .7s ${site.ease}` },
  cross: { rotate: "-45deg" },
  spin: {
    rotate: { default: "0deg", [stylex.when.ancestor(":hover")]: "90deg" },
    transition: `rotate .7s ${site.ease}`,
  },
  panel: {
    height: 0,
    interpolateSize: "allow-keywords",
    opacity: 0,
    filter: "blur(5px)",
    transition: {
      default: `height .7s ${site.ease},opacity .7s ${site.ease},filter .7s ${site.ease}`,
      "@media (prefers-reduced-motion:reduce)": "none",
    },
  },
  open: { height: "auto", opacity: 1, filter: "none" },
  copy: {
    margin: 0,
    padding: "0 24px 16px",
    maxWidth: "58ch",
    fontSize: 16,
    lineHeight: 1.5,
    color: paintColor.ink64,
    textWrap: "pretty",
  },
});
