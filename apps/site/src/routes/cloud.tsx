import * as stylex from "@stylexjs/stylex";
import { createFileRoute } from "@tanstack/react-router";
import { ArrowRightIcon, Icon } from "inkling-ui/icons";
import { useRef } from "react";
import { downloadColor as d, paintColor as c } from "../tokens.stylex.ts";
import { media, site } from "../landing/site.stylex.ts";
import { column } from "../landing/type.ts";
import { seo } from "../layout/seo.ts";
import { Chapter, Facts } from "../pages/Chapter.tsx";
import { chapter, links, paper } from "../pages/editorial.ts";
const narrow = "@media (max-width: 820px)";
import { FragmentUrl } from "../pages/FragmentUrl.tsx";
import { pose } from "../pages/LiveBlot.tsx";
import { PaintedTop } from "../pages/PaintedTop.tsx";
import { pageStyles } from "../pages/PageTop.tsx";
import { useTextReveal } from "../pages/motion.ts";

export const Route = createFileRoute("/cloud")({
  head: () =>
    seo({
      title: "Inkling Cloud",
      description:
        "Optional sync for inkling. The same library on every computer and in any browser, encrypted your way, with read-only shared Piles and Trails. Invite-only beta.",
      path: "/cloud",
    }),
  component: Cloud,
});

const s = stylex.create({
  actions: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    justifyContent: "center",
    columnGap: "26px",
    rowGap: "16px",
    marginTop: "clamp(26px, 4svh, 40px)",
  },
  button: {
    gap: "10px",
    boxShadow: `0 18px 40px -12px ${d.buttonShadow}`,
  },
  status: {
    marginTop: "clamp(22px, 3.4svh, 34px)",
    marginBottom: 0,
    fontFamily: site.mono,
    fontSize: "12px",
    letterSpacing: "0.14em",
    textTransform: "uppercase",
    color: c.cream72,
    textShadow: `0 2px 10px ${d.metaShadow}`,
  },
  // The two encryption modes side by side, parted by a hairline rather than boxed.
  pair: {
    display: "grid",
    gridTemplateColumns: { default: "repeat(2, minmax(0, 1fr))", [media.phone]: "1fr" },
    maxWidth: "760px",
    marginTop: "6px",
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: c.ink12,
  },
  mode: {
    display: "flex",
    flexDirection: "column",
    gap: "10px",
    paddingTop: "22px",
    paddingRight: { default: "28px", [media.phone]: 0 },
    paddingBottom: { default: 0, [media.phone]: "24px" },
  },
  second: {
    paddingLeft: { default: "28px", [media.phone]: 0 },
    paddingRight: 0,
    borderLeftWidth: { default: "1px", [media.phone]: 0 },
    borderLeftStyle: "solid",
    borderLeftColor: c.ink12,
    borderTopWidth: { default: 0, [media.phone]: "1px" },
    borderTopStyle: "solid",
    borderTopColor: c.ink12,
  },
  modeName: {
    margin: 0,
    fontSize: "21px",
    fontWeight: 750,
    letterSpacing: "-0.025em",
    lineHeight: 1.2,
  },
  modeTag: {
    fontFamily: site.mono,
    fontSize: "11px",
    letterSpacing: "0.12em",
    textTransform: "uppercase",
    color: c.copper,
  },
  modeText: {
    margin: 0,
    fontSize: "16px",
    lineHeight: 1.58,
    color: c.ink76,
    textWrap: "pretty",
  },
  open: { color: c.ink, fontWeight: 650 },
  planned: { color: c.ink64, fontWeight: 500 },
  closing: {
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
    textAlign: "center",
    paddingTop: { default: "clamp(72px, 9vw, 120px)", [narrow]: "56px" },
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: c.ink12,
  },
  closingTitle: {
    margin: 0,
    maxWidth: "16ch",
    fontSize: "clamp(36px, 4.6vw, 64px)",
    fontWeight: 800,
    lineHeight: 1.02,
    letterSpacing: "-0.045em",
    textWrap: "balance",
  },
  closingText: {
    maxWidth: "46ch",
    marginTop: "20px",
    marginBottom: "30px",
    marginInline: 0,
    fontSize: "18px",
    lineHeight: 1.55,
    color: c.ink64,
    textWrap: "balance",
  },
  closingActions: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    justifyContent: "center",
    columnGap: "26px",
    rowGap: "14px",
  },
  arrow: {
    transform: { default: null, [stylex.when.ancestor(":hover")]: "translateX(3px)" },
    transition: { default: `transform .35s ${site.ease}`, [media.reduced]: "none" },
  },
});

function Cloud() {
  const ref = useRef<HTMLElement>(null);
  useTextReveal(ref);
  return (
    <main id="main" tabIndex={-1} ref={ref} {...stylex.props(pageStyles.main)}>
      <PaintedTop
        art="clouds"
        mood={pose.calm}
        title="Inkling"
        accent="Cloud."
        text="The same library on every computer you use, and in any browser. Encrypted the way you choose. Yours to switch off."
      >
        <div {...stylex.props(s.actions)}>
          <a
            href="/pricing"
            {...stylex.props(
              stylex.defaultMarker(),
              pageStyles.button,
              pageStyles.paperButton,
              s.button,
            )}
          >
            <span>See pricing</span>
            <Icon
              icon={ArrowRightIcon}
              size={15}
              strokeWidth={2.6}
              aria-hidden="true"
              {...stylex.props(s.arrow)}
            />
          </a>
          <a href="/security" {...stylex.props(links.inline, links.night)}>
            How it is secured
          </a>
        </div>
      </PaintedTop>

      <div {...stylex.props(paper.section)}>
        <div {...stylex.props(column.wrap)}>
          <div {...stylex.props(paper.opening)}>
            <p {...stylex.props(paper.kicker)}>What it is</p>
            <p {...stylex.props(paper.lede)}>
              inkling needs no account on one computer.{" "}
              <span {...stylex.props(paper.ledeSoft)}>
                Cloud is for when you have more than one, or none with you.
              </span>
            </p>
          </div>

          <Chapter id="sync" number="01" title="Every desk," accent="one library.">
            <p {...stylex.props(chapter.text)}>
              Save a page on your laptop and it is on your desktop a moment later. Each computer
              still keeps its own SQLite database, so search stays instant and the whole library
              works with the Wi-Fi off. When you reconnect, the changes catch up.
            </p>
            <Facts
              rows={[
                ["Source of truth", "The SQLite library on each computer"],
                ["Offline", "Everything: reading, saving, search, OCR"],
                ["Computers", "Windows, macOS and Linux, in any mix"],
              ]}
            />
          </Chapter>

          <Chapter id="web" number="02" title="A browser" accent="is enough.">
            <p {...stylex.props(chapter.text)}>
              On a borrowed laptop, or a work machine you cannot install things on, sign in at{" "}
              <code {...stylex.props(chapter.code)}>app.getinkling.dev</code>. Your library is there
              to read, search and add to.
            </p>
          </Chapter>

          <Chapter id="encryption" number="03" title="Two ways to" accent="hold the keys.">
            <p {...stylex.props(chapter.text)}>
              You pick one when you sign up. Both encrypt your library in transit and at rest. The
              difference is who can open it.
            </p>
            <div {...stylex.props(s.pair)}>
              <div {...stylex.props(s.mode)}>
                <span {...stylex.props(s.modeTag)}>Easier to live with</span>
                <h3 {...stylex.props(s.modeName)}>Managed Encryption</h3>
                <p {...stylex.props(s.modeText)}>
                  The service manages the keys. Sign in with a passkey, or a password and
                  two-factor. If you forget your password, you can get back in.
                </p>
              </div>
              <div {...stylex.props(s.mode, s.second)}>
                <span {...stylex.props(s.modeTag)}>Only you can read it</span>
                <h3 {...stylex.props(s.modeName)}>Zero-Knowledge E2EE</h3>
                <p {...stylex.props(s.modeText)}>
                  Your library is encrypted on your computer before it leaves, with keys we never
                  see. You keep a 24-word recovery key. Lose it and every signed-in device, and
                  nobody can bring the library back. That includes us.
                </p>
              </div>
            </div>
            <div {...stylex.props(links.row)}>
              <a href="/security#encryption" {...stylex.props(links.inline)}>
                Compare them side by side
              </a>
            </div>
          </Chapter>

          <Chapter id="sharing" number="04" title="Share one Pile," accent="not the rest.">
            <p {...stylex.props(chapter.text)}>
              Make a read-only link to one Pile or Trail and send it to anyone. They do not need
              inkling or an account. The key that unlocks it sits after the{" "}
              <code {...stylex.props(chapter.code)}>#</code> in the link, and browsers never send
              that part to a server. So we store it without the means to open it.
            </p>
            <FragmentUrl />
            <p {...stylex.props(chapter.text)}>
              Anyone who has the link can look, so treat it like a key. Revoke it and it stops
              working.
            </p>
          </Chapter>

          <Chapter id="regions" number="05" title="Choose where" accent="it lives.">
            <p {...stylex.props(chapter.text)}>
              You pick a region when you sign up, and your library is stored there. Americas is open
              during the beta. Europe and Asia-Pacific will follow as more people ask for them.
            </p>
            <Facts
              rows={[
                [
                  "Americas",
                  <span key="americas" {...stylex.props(s.open)}>
                    Open in the beta
                  </span>,
                ],
                [
                  "Europe",
                  <span key="europe" {...stylex.props(s.planned)}>
                    Planned
                  </span>,
                ],
                [
                  "Asia-Pacific",
                  <span key="apac" {...stylex.props(s.planned)}>
                    Planned
                  </span>,
                ],
              ]}
            />
          </Chapter>

          <Chapter id="leaving" number="06" title="Leave" accent="whenever.">
            <p {...stylex.props(chapter.text)}>
              Cloud is something you add. inkling never needs it. Turn it off and the app goes on
              working by itself, with your SQLite database and your files exactly where they were on
              your computer.
            </p>
          </Chapter>

          <section {...stylex.props(s.closing)}>
            <h2 {...stylex.props(s.closingTitle)}>
              Cloud is in <em {...stylex.props(chapter.accent)}>invite-only beta.</em>
            </h2>
            <p {...stylex.props(s.closingText)}>
              Nothing is charged while the beta runs. The desktop app stays free and open source
              either way.
            </p>
            <div {...stylex.props(s.closingActions)}>
              <a
                href="/pricing"
                {...stylex.props(stylex.defaultMarker(), pageStyles.button, s.button)}
              >
                <span>See pricing</span>
                <Icon
                  icon={ArrowRightIcon}
                  size={15}
                  strokeWidth={2.6}
                  aria-hidden="true"
                  {...stylex.props(s.arrow)}
                />
              </a>
              <a href="/security" {...stylex.props(links.inline)}>
                Read about security
              </a>
              <a href="/legal/terms" {...stylex.props(links.inline)}>
                Terms of Service
              </a>
            </div>
          </section>
        </div>
      </div>
    </main>
  );
}
