import * as stylex from "@stylexjs/stylex";
import { createFileRoute } from "@tanstack/react-router";
import { ArrowUpRightIcon, DatabaseIcon, Icon, MonitorIcon } from "inkling-ui/icons";
import { useRef, useState } from "react";
import { downloadColor as d, paintColor as c } from "../tokens.stylex.ts";
import { media, site } from "../landing/site.stylex.ts";
import { column } from "../landing/type.ts";
import { repository } from "../layout/links.ts";
import { seo } from "../layout/seo.ts";
import { Chapter, Facts } from "../pages/Chapter.tsx";
import { Choice } from "../pages/Choice.tsx";
import { chapter, links, paper } from "../pages/editorial.ts";
const narrow = "@media (max-width: 820px)";
import { FragmentUrl } from "../pages/FragmentUrl.tsx";
import { pose } from "../pages/LiveBlot.tsx";
import { PaintedTop } from "../pages/PaintedTop.tsx";
import { pageStyles } from "../pages/PageTop.tsx";
import { useTextReveal } from "../pages/motion.ts";

export const Route = createFileRoute("/security")({
  head: () =>
    seo({
      title: "Security · inkling",
      description:
        "How inkling keeps your library safe: a local-first SQLite and Rust core, hardened capture, Managed or Zero-Knowledge encryption for Cloud, keys kept out of shared links, and private vulnerability reports.",
      path: "/security",
    }),
  component: Security,
});

const advisories = `${repository}/security/advisories/new`;

type Mode = "managed" | "zero";

const modeOptions = [
  { key: "managed", label: "Managed" },
  { key: "zero", label: "Zero-knowledge" },
] as const;

// What each Cloud encryption mode keeps where. Kept in step with section 4 of the Privacy Policy.
const modes: Record<
  Mode,
  {
    name: string;
    summary: string;
    device: string[];
    servers: string[];
    signIn: string;
    recovery: string;
    readable: string;
  }
> = {
  managed: {
    name: "Managed Encryption",
    summary:
      "The service manages the keys, so signing in and getting back in work the way they do with any account you already have.",
    device: ["Your SQLite library and files", "A signed-in session"],
    servers: [
      "Your synced library, encrypted at rest",
      "The keys that decrypt it, held by the service",
      "Account details and sync records",
    ],
    signIn: "A passkey, or a password with two-factor.",
    recovery: "Standard account recovery through your email and second factor.",
    readable:
      "Technically, yes. Staff look only when you ask for support, to investigate abuse or a security incident, or when the law requires it. Each access is logged.",
  },
  zero: {
    name: "Zero-Knowledge E2EE",
    summary:
      "Your library is encrypted on your computer before it leaves. We hold ciphertext, and nothing that unlocks it.",
    device: [
      "Your SQLite library and files",
      "The keys, made from secrets only you hold",
      "Your 24-word recovery key, wherever you keep it",
    ],
    servers: [
      "Ciphertext only",
      "Account details and sync records",
      "Object sizes, timestamps and quota, to run the service",
    ],
    signIn:
      "A passkey, or a password with two-factor. Unlocking the library happens on your device.",
    recovery:
      "Any signed-in device, or your 24-word recovery key. Lose all of them and nobody can recover the library, us included.",
    readable:
      "No. We cannot decrypt it, reset your keys, or produce readable content for anyone, including in answer to legal process.",
  },
};

const reading = [
  { label: "Privacy Policy", href: "/legal/privacy" },
  { label: "Subprocessors", href: "/legal/subprocessors" },
  { label: "Cookie Notice", href: "/legal/cookies" },
  { label: "Inkling Cloud", href: "/cloud" },
];

const swap = stylex.keyframes({ from: { opacity: 0, transform: "translateY(8px)" } });

const s = stylex.create({
  compare: {
    display: "flex",
    flexDirection: "column",
    gap: "28px",
    maxWidth: "820px",
    marginTop: "8px",
  },
  modeHead: { display: "flex", flexDirection: "column", gap: "10px" },
  modeName: {
    margin: 0,
    fontSize: "clamp(24px, 2.4vw, 30px)",
    fontWeight: 800,
    letterSpacing: "-0.035em",
    lineHeight: 1.1,
  },
  modeSummary: {
    margin: 0,
    maxWidth: "56ch",
    fontSize: "17px",
    lineHeight: 1.55,
    color: c.ink76,
    textWrap: "pretty",
  },
  // Device and servers side by side, parted by a hairline.
  split: {
    display: "grid",
    gridTemplateColumns: { default: "repeat(2, minmax(0, 1fr))", [media.phone]: "1fr" },
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: c.ink,
  },
  side: {
    display: "flex",
    flexDirection: "column",
    gap: "4px",
    paddingTop: "20px",
    paddingBottom: "8px",
    paddingRight: { default: "28px", [media.phone]: 0 },
  },
  server: {
    paddingLeft: { default: "28px", [media.phone]: 0 },
    paddingRight: 0,
    borderLeftWidth: { default: "1px", [media.phone]: 0 },
    borderLeftStyle: "solid",
    borderLeftColor: c.ink12,
    borderTopWidth: { default: 0, [media.phone]: "1px" },
    borderTopStyle: "solid",
    borderTopColor: c.ink12,
  },
  sideLabel: {
    display: "inline-flex",
    alignItems: "center",
    gap: "8px",
    marginBottom: "8px",
    fontFamily: site.mono,
    fontSize: "11.5px",
    letterSpacing: "0.12em",
    textTransform: "uppercase",
    color: c.ink64,
  },
  sideIcon: { color: c.copper },
  sideList: { display: "grid", margin: 0, padding: 0, listStyleType: "none" },
  sideItem: {
    paddingBlock: "11px",
    fontSize: "16px",
    lineHeight: 1.45,
    fontWeight: 550,
    borderBottomWidth: { default: "1px", ":last-child": 0 },
    borderBottomStyle: "solid",
    borderBottomColor: c.ink07,
  },
  change: {
    animationName: { default: swap, [media.reduced]: "none" },
    animationDuration: ".42s",
    animationTimingFunction: site.ease,
    animationFillMode: "both",
  },
  later: { animationDelay: ".06s" },
  last: { animationDelay: ".12s" },
  actions: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    columnGap: "26px",
    rowGap: "14px",
    marginTop: "6px",
  },
  button: { gap: "9px", height: "50px", paddingInline: "24px" },
  status: { color: c.ink64, fontWeight: 500 },
  open: { fontWeight: 650 },
  reading: {
    display: "grid",
    gridTemplateColumns: { default: "minmax(200px, 320px) minmax(0, 1fr)", [narrow]: "1fr" },
    columnGap: "64px",
    rowGap: "16px",
    paddingTop: "44px",
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: c.ink12,
  },
  heroLinks: {
    display: "flex",
    flexWrap: "wrap",
    justifyContent: "center",
    columnGap: "24px",
    rowGap: "12px",
    marginTop: "clamp(24px, 3.6svh, 36px)",
    textShadow: `0 2px 10px ${d.metaShadow}`,
  },
});

function Comparison() {
  const [mode, setMode] = useState<Mode>("zero");
  const spec = modes[mode];
  return (
    <div {...stylex.props(s.compare)}>
      <Choice
        label="Encryption mode"
        options={modeOptions}
        value={mode}
        onChange={setMode}
        tone="paper"
      />
      <div key={`${mode}-head`} aria-live="polite" {...stylex.props(s.modeHead, s.change)}>
        <h3 {...stylex.props(s.modeName)}>{spec.name}</h3>
        <p {...stylex.props(s.modeSummary)}>{spec.summary}</p>
      </div>
      <div {...stylex.props(s.split)}>
        <div {...stylex.props(s.side)}>
          <span {...stylex.props(s.sideLabel)}>
            <Icon
              icon={MonitorIcon}
              size={14}
              strokeWidth={2.2}
              aria-hidden="true"
              {...stylex.props(s.sideIcon)}
            />
            On your device
          </span>
          <ul key={`${mode}-device`} {...stylex.props(s.sideList, s.change, s.later)}>
            {spec.device.map((item) => (
              <li key={item} {...stylex.props(s.sideItem)}>
                {item}
              </li>
            ))}
          </ul>
        </div>
        <div {...stylex.props(s.side, s.server)}>
          <span {...stylex.props(s.sideLabel)}>
            <Icon
              icon={DatabaseIcon}
              size={14}
              strokeWidth={2.2}
              aria-hidden="true"
              {...stylex.props(s.sideIcon)}
            />
            On our servers
          </span>
          <ul key={`${mode}-servers`} {...stylex.props(s.sideList, s.change, s.later)}>
            {spec.servers.map((item) => (
              <li key={item} {...stylex.props(s.sideItem)}>
                {item}
              </li>
            ))}
          </ul>
        </div>
      </div>
      <div key={`${mode}-facts`} {...stylex.props(s.change, s.last)}>
        <Facts
          rows={[
            ["Signing in", spec.signIn],
            ["If you lose access", spec.recovery],
            ["Can we read it", spec.readable],
          ]}
        />
      </div>
    </div>
  );
}

function Security() {
  const ref = useRef<HTMLElement>(null);
  useTextReveal(ref);
  return (
    <main id="main" tabIndex={-1} ref={ref} {...stylex.props(pageStyles.main)}>
      <PaintedTop
        art="nocturne"
        mood={pose.attentive}
        title="Security,"
        accent="in the open."
        text="Your library starts on your own computer and stays there unless you add Cloud. Here is how each part is built, and how to reach us when something looks wrong."
      >
        <div {...stylex.props(s.heroLinks)}>
          <a href="#encryption" {...stylex.props(links.inline, links.night)}>
            Encryption modes
          </a>
          <a href="#disclosure" {...stylex.props(links.inline, links.night)}>
            Report a vulnerability
          </a>
        </div>
      </PaintedTop>

      <div {...stylex.props(paper.section)}>
        <div {...stylex.props(column.wrap)}>
          <div {...stylex.props(paper.opening)}>
            <p {...stylex.props(paper.kicker)}>The short version</p>
            <p {...stylex.props(paper.lede)}>
              Most of what keeps a library safe is where it lives.{" "}
              <span {...stylex.props(paper.ledeSoft)}>With inkling, that is your computer.</span>
            </p>
          </div>

          <Chapter id="local" number="01" title="Your computer" accent="comes first.">
            <p {...stylex.props(chapter.text)}>
              inkling is a desktop app with a Rust core and one SQLite database. Search, OCR, the
              reader and Trails all run on your machine, with the models shipped inside the app.
              There is no telemetry and no account. The app goes online only when you save a link,
              press play on an embed, or check for an update.
            </p>
            <Facts
              rows={[
                ["Library", "One SQLite file and a folder of assets"],
                ["Engine", "Rust, running locally"],
                ["Telemetry", "None"],
                ["Browser extension", "Talks only to the app, over 127.0.0.1"],
              ]}
            />
            <div {...stylex.props(links.row)}>
              <a href="/legal/privacy" {...stylex.props(links.inline)}>
                Every time the app goes online
              </a>
            </div>
          </Chapter>

          <Chapter id="encryption" number="02" title="Two ways to" accent="hold the keys.">
            <p {...stylex.props(chapter.text)}>
              Inkling Cloud is optional. If you use it, you pick how your library is encrypted when
              you sign up. Both modes use TLS in transit and encryption at rest. What changes is who
              holds the keys.
            </p>
            <Comparison />
          </Chapter>

          <Chapter id="capture" number="03" title="Saving the web," accent="carefully.">
            <p {...stylex.props(chapter.text)}>
              Every page you save is treated as untrusted. inkling fetches it, strips scripts and
              other active content, and shows the clean copy in a reader held to a strict Content
              Security Policy.
            </p>
            <p {...stylex.props(chapter.text)}>
              Before a fetch goes out, inkling checks where the address really points. Requests to
              private, loopback and link-local networks are refused, so a saved link cannot be
              turned into a way to reach your router or the other machines around you.
            </p>
            <Facts
              rows={[
                ["Saved pages", "Sanitized before they are stored or shown"],
                ["Reader", "A strict Content Security Policy"],
                ["Fetching", "Private and local addresses refused"],
                ["Embeds", "Load only when you press play"],
              ]}
            />
          </Chapter>

          <Chapter id="sharing" number="04" title="Shared links" accent="keep their key.">
            <p {...stylex.props(chapter.text)}>
              A shared Pile or Trail is encrypted, and the key to it lives after the{" "}
              <code {...stylex.props(chapter.code)}>#</code> in its link. Browsers keep that part to
              themselves and never send it with a request, so our servers store it without the means
              to open it.
            </p>
            <FragmentUrl />
            <p {...stylex.props(chapter.text)}>
              Anyone holding the full link can read what you shared, and it may sit in their browser
              history. Share it the way you would share a key, and revoke it when you are done.
            </p>
          </Chapter>

          <Chapter id="regions" number="05" title="Regions" accent="that stay put.">
            <p {...stylex.props(chapter.text)}>
              Your Cloud library is stored in the region you choose at signup. It is not moved out
              of that region, except to deliver encrypted files, keep the service secure, or meet a
              legal obligation.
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
                  <span key="europe" {...stylex.props(s.status)}>
                    Planned
                  </span>,
                ],
                [
                  "Asia-Pacific",
                  <span key="apac" {...stylex.props(s.status)}>
                    Planned
                  </span>,
                ],
              ]}
            />
          </Chapter>

          <Chapter id="disclosure" number="06" title="Found something?" accent="Tell us privately.">
            <p {...stylex.props(chapter.text)}>
              Report a vulnerability through GitHub Security Advisories. The report stays private
              between you and the maintainers. Please keep details out of public issues.
            </p>
            <Facts
              rows={[
                ["GitHub", "Security Advisories, private by default"],
                [
                  "Email",
                  <span key="email">
                    <code {...stylex.props(chapter.code)}>security@getinkling.dev</code>{" "}
                    <span {...stylex.props(s.status)}>(opening soon)</span>
                  </span>,
                ],
                ["Public issues", "Please leave vulnerability details out of them"],
              ]}
            />
            <div {...stylex.props(s.actions)}>
              <a
                href={advisories}
                target="_blank"
                rel="noreferrer"
                {...stylex.props(stylex.defaultMarker(), pageStyles.button, s.button)}
              >
                <span>Open a private report</span>
                <Icon icon={ArrowUpRightIcon} size={15} strokeWidth={2.4} aria-hidden="true" />
              </a>
              <a href={repository} target="_blank" rel="noreferrer" {...stylex.props(links.inline)}>
                <span>Read the source</span>
                <Icon icon={ArrowUpRightIcon} size={13} strokeWidth={2.4} aria-hidden="true" />
              </a>
            </div>
          </Chapter>

          <nav aria-label="Further reading" {...stylex.props(s.reading)}>
            <p {...stylex.props(paper.kicker)}>Further reading</p>
            <div {...stylex.props(links.row)}>
              {reading.map(({ label, href }) => (
                <a key={href} href={href} {...stylex.props(links.inline)}>
                  {label}
                </a>
              ))}
            </div>
          </nav>
        </div>
      </div>
    </main>
  );
}
