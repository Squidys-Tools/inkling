import * as stylex from "@stylexjs/stylex";
import { color, font, radius } from "inkling-ui/tokens.stylex";
import { paintColor } from "../tokens.stylex.ts";
import { useRef } from "react";
import { LiveBlot, pose } from "../pages/LiveBlot.tsx";
import { column, type as display } from "../landing/type.ts";
import { repository } from "../layout/links.ts";
import { pageStyles } from "../pages/PageTop.tsx";
import { Wire } from "../pages/Wire.tsx";
import { useTextReveal } from "../pages/motion.ts";
import { ArrowUpRightIcon, Icon } from "inkling-ui/icons";
import { createFileRoute } from "@tanstack/react-router";
import { page } from "../layout/page.ts";
import { seo } from "../layout/seo.ts";
import { type } from "../parts/type.ts";

export const Route = createFileRoute("/privacy")({
  head: () =>
    seo({
      title: "Privacy · inkling",
      description:
        "The inkling desktop app needs no account and runs no analytics. Your library is one folder on your computer. Here is every time the app goes online.",
      path: "/privacy",
    }),
  component: Privacy,
});

// Every request the app makes. A new one in the code needs a row here; see
// FRAME_ORIGINS in packages/ingestion/src/frame-origins.ts for the players.
const online = [
  {
    when: "You save a link",
    what: "inkling fetches that page, its images and any media it points to, to make the card and a readable copy.",
  },
  {
    when: "You save a book",
    what: "When neither the book's page nor its EPUB has a cover, inkling asks Open Library for one. The request carries only the book's ISBN.",
  },
  {
    when: "A saved link is on screen",
    what: "The picture on a link card, a video's preview frame and the pictures inside a saved article load from the site they came from.",
  },
  {
    when: "You press play",
    what: "Players from YouTube, Vimeo, Loom, Spotify, SoundCloud and Twitch load from those sites.",
  },
  {
    when: "You load a post from X",
    what: "Choosing Load post from X shows the post through X's own embed.",
  },
  {
    when: "inkling starts, or you check for updates",
    what: "On Windows and Linux, inkling asks GitHub whether a newer version exists. The request carries the app's version and nothing from your library.",
  },
  {
    when: "You turn on access from other devices",
    what: "inkling connects to our signaling server, which only introduces browsers signed in to your inkling account to this computer. Your library never passes through it. If a network blocks a direct connection, the encrypted connection may be relayed through Cloudflare. You can name your own signaling server instead.",
  },
];

const folders = [
  { system: "Windows", path: "%APPDATA%\\com.inkling.library" },
  { system: "macOS", path: "~/Library/Application Support/com.inkling.library" },
  { system: "Linux", path: "~/.config/com.inkling.library" },
];

const local = [
  "Reading the words in images and scanned PDFs",
  "Pulling a clean copy out of an article",
  "Understanding what a picture or a note is about, for search",
  "Every search you run",
];

function Privacy() {
  const ref = useRef<HTMLElement>(null);
  useTextReveal(ref);
  return (
    <main id="main" tabIndex={-1} ref={ref} {...stylex.props(pageStyles.main)}>
      <section
        data-st-03="22"
        data-st-mobile-resolution="10"
        data-st-height="22vh"
        data-st-start="bottom 94%"
        {...stylex.props(pageStyles.dark, styles.open)}
      >
        <div {...stylex.props(column.wrap)}>
          <LiveBlot pose={pose.calm} size={118} follow style={styles.heroBlot} />
          <h1
            data-reveal-03=""
            {...stylex.props(display.display, pageStyles.display, styles.heroTitle)}
          >
            Your library{" "}
            <em {...stylex.props(display.accent, pageStyles.accent, styles.heroAccent)}>
              stays yours.
            </em>
          </h1>
          <p
            data-reveal-03=""
            data-delay="0.5"
            data-stagger="0.018"
            {...stylex.props(styles.heroIntro)}
          >
            No account. No analytics. Nothing social. What you save is one database file and a
            folder, on your own disk.
          </p>
        </div>
      </section>
      <Wire />
      <section {...stylex.props(styles.check)}>
        <div {...stylex.props(column.wrap)}>
          <h2 data-reveal-03="" data-scroll="" {...stylex.props(display.display)}>
            Don’t take our word <em {...stylex.props(display.accent)}>for it.</em>
          </h2>
          <p {...stylex.props(styles.checkCopy)}>
            The whole app is open source, so you can read exactly what it does.
          </p>
          <a
            href={repository}
            target="_blank"
            rel="noreferrer"
            {...stylex.props(pageStyles.button, styles.githubButton)}
          >
            <span>Read the code on GitHub</span>
            <Icon icon={ArrowUpRightIcon} size={15} strokeWidth={2.4} aria-hidden="true" />
          </a>
        </div>
      </section>
      <details {...stylex.props(column.wrap, styles.details)}>
        <summary {...stylex.props(styles.summary)}>Full privacy details</summary>
        <div {...stylex.props(page.column, styles.main)}>
          <p {...stylex.props(type.lede)}>
            The desktop app needs no account and runs no analytics, and your library never goes to a
            server. What you save lives in one folder on your computer, and everything inkling does
            with it happens there too.
          </p>

          <section {...stylex.props(styles.section)}>
            <h2 {...stylex.props(type.heading)}>Where it lives</h2>
            <p {...stylex.props(type.body)}>
              One SQLite database, <code {...stylex.props(styles.code)}>library.sqlite3</code>, and
              an <code {...stylex.props(styles.code)}>assets</code> folder with the files you saved.
              You can export a full copy from Settings whenever you like, and open it in any SQLite
              tool.
            </p>
            <dl {...stylex.props(styles.paths)}>
              {folders.map(({ system, path }) => (
                <div key={system} {...stylex.props(styles.pathRow)}>
                  <dt {...stylex.props(styles.pathSystem)}>{system}</dt>
                  <dd {...stylex.props(styles.path)}>{path}</dd>
                </div>
              ))}
            </dl>
          </section>

          <section {...stylex.props(styles.section)}>
            <h2 {...stylex.props(type.heading)}>What runs on your computer</h2>
            <p {...stylex.props(type.body)}>
              The text and image models ship inside the app. Nothing you save is sent anywhere to be
              processed, and nothing about how you use inkling is reported.
            </p>
            <ul {...stylex.props(styles.list)}>
              {local.map((item) => (
                <li key={item}>{item}</li>
              ))}
            </ul>
          </section>

          <section {...stylex.props(styles.section)}>
            <h2 {...stylex.props(type.heading)}>Every time it goes online</h2>
            <p {...stylex.props(type.body)}>
              This is the whole list. Apart from one update check when inkling starts, nothing goes
              out unless you save a link or press a button.
            </p>
            <dl {...stylex.props(styles.online)}>
              {online.map(({ when, what }) => (
                <div key={when} {...stylex.props(styles.onlineRow)}>
                  <dt {...stylex.props(type.subheading)}>{when}</dt>
                  <dd {...stylex.props(type.body, styles.flush)}>{what}</dd>
                </div>
              ))}
            </dl>
            <p {...stylex.props(type.body)}>
              The Chrome extension sends the page address to inkling on your own computer and
              nowhere else.
            </p>
          </section>

          <section {...stylex.props(styles.section)}>
            <h2 {...stylex.props(type.heading)}>This website</h2>
            <p {...stylex.props(type.body)}>
              Outside the beta waitlist page, this site sets no cookies and runs no analytics.
              Downloads come from GitHub.
            </p>
            <p {...stylex.props(type.body)}>
              The waitlist page loads Clerk, the service that holds the list. The address you enter
              there is stored by Clerk, and we use it only to tell you when a stable beta is ready.
              Clerk may set its own cookies on that page.
            </p>
          </section>
        </div>
      </details>
    </main>
  );
}

const styles = stylex.create({
  main: {
    display: "flex",
    flexDirection: "column",
    gap: "32px",
    paddingBlock: "24px",
    colorScheme: "dark",
    backgroundColor: color.window,
    color: color.ink,
  },
  open: {
    boxSizing: "border-box",
    display: "grid",
    placeItems: "center",
    minHeight: "max(100svh, 640px)",
    padding: "150px 0 22vh",
  },
  heroBlot: { margin: "0 auto 34px" },
  heroTitle: { fontSize: "clamp(46px, 8.4vw, 128px)" },
  heroAccent: { display: "block" },
  heroIntro: {
    maxWidth: "760px",
    margin: "40px auto 0",
    fontSize: "clamp(22px, 2.5vw, 34px)",
    lineHeight: 1.36,
    letterSpacing: "-0.02em",
    fontWeight: 600,
    textWrap: "balance",
  },
  check: { padding: "clamp(50px, 8vh, 90px) 0 clamp(80px, 11vh, 130px)", textAlign: "center" },
  checkCopy: {
    maxWidth: "520px",
    margin: "18px auto 28px",
    fontSize: "18px",
    lineHeight: 1.55,
    color: paintColor.ink64,
  },
  githubButton: { gap: "8px" },
  details: { paddingBottom: "32px" },
  summary: {
    cursor: "pointer",
    textAlign: "center",
    textDecoration: "underline",
    textUnderlineOffset: "4px",
  },
  section: {
    display: "flex",
    flexDirection: "column",
    gap: "18px",
    marginTop: "56px",
    maxWidth: "760px",
  },
  code: {
    paddingInline: "6px",
    paddingBlock: "2px",
    borderRadius: radius.control,
    backgroundColor: color.raised,
    color: color.inkStrong,
    fontFamily: font.mono,
    fontSize: "0.88em",
  },
  paths: { display: "flex", flexDirection: "column", margin: 0 },
  pathRow: {
    display: "grid",
    gridTemplateColumns: { default: "120px 1fr", "@media (max-width: 560px)": "1fr" },
    gap: "4px 16px",
    paddingBlock: "14px",
    borderBottomWidth: 1,
    borderBottomStyle: "solid",
    borderBottomColor: color.border,
  },
  pathSystem: { color: color.muted, fontSize: "15px" },
  path: {
    margin: 0,
    color: color.ink,
    fontFamily: font.mono,
    fontSize: "14px",
    overflowWrap: "anywhere",
  },
  list: {
    maxWidth: "60ch",
    display: "flex",
    flexDirection: "column",
    gap: "8px",
    margin: 0,
    paddingLeft: "20px",
    color: color.inkSoft,
    fontSize: "17px",
    lineHeight: 1.5,
  },
  online: { display: "flex", flexDirection: "column", margin: 0 },
  onlineRow: {
    display: "flex",
    flexDirection: "column",
    gap: "8px",
    paddingBlock: "20px",
    borderTopWidth: 1,
    borderTopStyle: "solid",
    borderTopColor: color.border,
    borderBottomWidth: { default: 0, ":last-child": 1 },
    borderBottomStyle: "solid",
    borderBottomColor: color.border,
  },
  flush: { marginLeft: 0 },
});
