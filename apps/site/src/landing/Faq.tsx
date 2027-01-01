import * as stylex from "@stylexjs/stylex";
import { paintColor } from "../tokens.stylex.ts";
import { ArrowUpRightIcon, Icon, PlusIcon } from "inkling-ui/icons";
import { useState, useId } from "react";
import { repository } from "../layout/links.ts";
import { site } from "./site.stylex.ts";
import { type } from "./type.ts";

const QUESTIONS = [
  [
    "Is it free?",
    "Yes. inkling is free and open source under the MIT license, with the full source on GitHub.",
  ],
  [
    "Which platforms are supported?",
    "Windows (x64), macOS (Apple silicon, via DMG or Homebrew), and Linux (x86_64 AppImage). Built-in updates pull directly from our release channel.",
  ],
  [
    "Where does my library live?",
    "Locally on your own disk: a single SQLite database and an assets folder for your saved files. You can back up or export everything anytime.",
  ],
  [
    "Does it work offline?",
    "Yes. Local search, embeddings, OCR, reader mode, and Trails all run on your machine. Network access is only used when you save a link, play remote embeds, or check for updates.",
  ],
  [
    "Can I save straight from my browser?",
    "Yes. A companion browser extension ships in the repository and sends pages directly to your local inkling instance.",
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
          <Icon icon={PlusIcon} size={16} strokeWidth={3} {...stylex.props(styles.spin)} />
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
      <div {...stylex.props(styles.content)}>
        <header {...stylex.props(styles.header)}>
          <h2 id="faq-title" {...stylex.props(type.display, styles.title)}>
            Frequently <em {...stylex.props(type.accent)}>asked.</em>
          </h2>
          <p {...stylex.props(styles.intro)}>
            Have another question?{" "}
            <a
              href={`${repository}/issues`}
              target="_blank"
              rel="noreferrer"
              {...stylex.props(styles.issueLink)}
            >
              <span>Open an issue on GitHub</span>
              <Icon icon={ArrowUpRightIcon} size={14} strokeWidth={2.4} aria-hidden="true" />
            </a>
          </p>
        </header>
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
const narrow = "@media (max-width: 820px)";

const styles = stylex.create({
  section: {
    boxSizing: "border-box",
    maxWidth: "1312px",
    marginInline: "auto",
    paddingTop: "clamp(56px, 8svh, 96px)",
    paddingInline: { default: 56, [wide]: 32, [narrow]: 20 },
    paddingBottom: { default: 96, [wide]: 64 },
    color: paintColor.ink,
  },
  content: {
    display: "grid",
    gridTemplateColumns: {
      default: "minmax(0, 1fr) minmax(0, 1.55fr)",
      [narrow]: "minmax(0, 1fr)",
    },
    columnGap: { default: "64px", [wide]: "40px" },
    rowGap: { default: "32px", [narrow]: "28px" },
    alignItems: "start",
  },
  header: {
    position: { default: "sticky", [narrow]: "static" },
    top: "108px",
    display: "grid",
    gap: "16px",
  },
  title: {
    margin: 0,
    fontSize: "clamp(36px, 4.2vw, 58px)",
    lineHeight: 1.04,
  },
  intro: {
    maxWidth: "32ch",
    margin: 0,
    color: paintColor.ink64,
    fontSize: { default: "16px", [wide]: "15px" },
    lineHeight: 1.5,
  },
  issueLink: {
    display: "inline-flex",
    alignItems: "center",
    gap: "4px",
    color: { default: paintColor.ink, ":hover": paintColor.cobalt },
    fontWeight: 550,
    textUnderlineOffset: "4px",
    textDecorationColor: { default: paintColor.ink22, ":hover": "currentColor" },
  },
  list: { display: "grid", gap: "8px" },
  card: {
    borderRadius: 16,
    overflow: "clip",
    backgroundColor: paintColor.cream,
    boxShadow: `0 0 0 1px ${paintColor.ink12}`,
  },
  trigger: {
    appearance: "none",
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
    borderStyle: "none",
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
    padding: "0 24px 18px",
    maxWidth: "58ch",
    fontSize: 16,
    lineHeight: 1.5,
    color: paintColor.ink64,
    textWrap: "pretty",
  },
});
