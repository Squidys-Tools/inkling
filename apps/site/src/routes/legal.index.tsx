import * as stylex from "@stylexjs/stylex";
import { createFileRoute } from "@tanstack/react-router";
import { ArrowRightIcon, Icon, ShieldCheckIcon } from "inkling-ui/icons";
import { type ReactNode, useRef } from "react";
import { paintColor as c } from "../tokens.stylex.ts";
import { media, site } from "../landing/site.stylex.ts";
import { column } from "../landing/type.ts";
import { reveal, useReveal } from "../landing/scrollMotion.ts";
import { seo } from "../layout/seo.ts";
import { legalDocuments } from "../pages/legalDocuments.ts";
import { parseLegal } from "../pages/legalMarkdown.ts";
import { pose } from "../pages/LiveBlot.tsx";
import { PageTop, pageStyles } from "../pages/PageTop.tsx";
import { useTextReveal } from "../pages/motion.ts";

export const Route = createFileRoute("/legal/")({
  head: () =>
    seo({
      title: "Legal · inkling",
      description:
        "inkling’s Privacy Policy, Terms of Service, Cookie Notice, Subprocessors and Open Source notice, in full.",
      path: "/legal",
    }),
  component: LegalIndex,
});

const narrow = "@media (max-width: 760px)";

const s = stylex.create({
  ground: {
    backgroundColor: c.paper,
    paddingTop: "28px",
    paddingBottom: { default: "130px", [narrow]: "88px" },
  },
  intro: {
    maxWidth: "62ch",
    marginTop: 0,
    marginBottom: "40px",
    marginInline: 0,
    fontSize: "17px",
    lineHeight: 1.6,
    color: c.ink64,
    textWrap: "pretty",
  },
  list: {
    marginBlock: 0,
    marginInline: 0,
    padding: 0,
    listStyleType: "none",
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: c.ink,
  },
  item: {
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.ink12,
  },
  row: {
    display: "grid",
    gridTemplateColumns: {
      default: "72px minmax(0, 1fr) minmax(140px, auto) 24px",
      [narrow]: "44px minmax(0, 1fr) 20px",
    },
    columnGap: { default: "24px", [narrow]: "14px" },
    rowGap: "6px",
    alignItems: "baseline",
    paddingBlock: { default: "30px", [narrow]: "22px" },
    color: c.ink,
    textDecoration: "none",
    outline: { default: "none", ":focus-visible": `2px solid ${c.copper}` },
    outlineOffset: "4px",
    borderRadius: "4px",
  },
  number: {
    fontFamily: site.mono,
    fontSize: "12px",
    letterSpacing: "0.14em",
    color: c.copper,
  },
  text: { display: "flex", flexDirection: "column", gap: "8px", minWidth: 0 },
  label: {
    fontSize: "clamp(24px, 2.6vw, 34px)",
    fontWeight: 800,
    letterSpacing: "-0.04em",
    lineHeight: 1.05,
    color: { default: c.ink, [stylex.when.ancestor(":hover")]: c.cobalt },
    transition: { default: "color .25s", [media.reduced]: "none" },
  },
  summary: {
    maxWidth: "58ch",
    fontSize: "15.5px",
    lineHeight: 1.5,
    color: c.ink64,
    textWrap: "pretty",
  },
  date: {
    display: { default: "block", [narrow]: "none" },
    fontFamily: site.mono,
    fontSize: "12px",
    letterSpacing: "0.04em",
    color: c.ink64,
    textAlign: "right",
    whiteSpace: "nowrap",
  },
  arrow: {
    alignSelf: "center",
    color: { default: c.ink22, [stylex.when.ancestor(":hover")]: c.ink },
    transform: { default: null, [stylex.when.ancestor(":hover")]: "translateX(4px)" },
    transition: { default: `transform .35s ${site.ease}, color .25s`, [media.reduced]: "none" },
  },
  also: {
    marginTop: "44px",
    marginBottom: "12px",
    fontFamily: site.mono,
    fontSize: "11.5px",
    letterSpacing: "0.14em",
    textTransform: "uppercase",
    color: c.ink64,
  },
  alsoList: { borderTopColor: c.ink12 },
  shield: { color: c.copper, transform: "translateY(3px)" },
});

const rows = legalDocuments.map((entry) => ({
  href: entry.path,
  label: entry.label,
  summary: entry.summary,
  date: parseLegal(entry.source).meta.find((meta) => meta.label === "Last updated")?.value,
}));

function Row({
  number,
  href,
  label,
  summary,
  date,
}: {
  number: ReactNode;
  href: string;
  label: string;
  summary: string;
  date?: string;
}) {
  return (
    <li {...stylex.props(s.item)}>
      <a href={href} {...stylex.props(stylex.defaultMarker(), s.row)}>
        <span {...stylex.props(s.number)}>{number}</span>
        <span {...stylex.props(s.text)}>
          <span {...stylex.props(s.label)}>{label}</span>
          <span {...stylex.props(s.summary)}>{summary}</span>
        </span>
        <span {...stylex.props(s.date)}>{date ? `Updated ${date}` : ""}</span>
        <Icon
          icon={ArrowRightIcon}
          size={18}
          strokeWidth={2.4}
          aria-hidden="true"
          {...stylex.props(s.arrow)}
        />
      </a>
    </li>
  );
}

function LegalIndex() {
  const ref = useRef<HTMLElement>(null);
  useTextReveal(ref);
  const [listRef, shown] = useReveal<HTMLDivElement>();
  return (
    <main id="main" tabIndex={-1} ref={ref} {...stylex.props(pageStyles.main)}>
      <PageTop
        title="Legal,"
        accent="in full."
        mood={pose.calm}
        text="Every policy that applies to inkling, written to be read. A short summary opens each one, and the complete text follows."
      />
      <div {...stylex.props(s.ground)}>
        <div ref={listRef} {...stylex.props(column.wrap, reveal.hidden, shown && reveal.shown)}>
          <p {...stylex.props(s.intro)}>
            The desktop app needs no account and sends us nothing, so most of what follows is about
            Inkling Cloud and this website.
          </p>
          <ol {...stylex.props(s.list)}>
            {rows.map((row, i) => (
              <Row key={row.href} number={String(i + 1).padStart(2, "0")} {...row} />
            ))}
          </ol>
          <p {...stylex.props(s.also)}>Not a legal document, but related</p>
          <ul {...stylex.props(s.list, s.alsoList)}>
            <Row
              number={
                <Icon
                  icon={ShieldCheckIcon}
                  size={16}
                  strokeWidth={2.2}
                  aria-hidden="true"
                  {...stylex.props(s.shield)}
                />
              }
              href="/security"
              label="Security"
              summary="How inkling is built to keep your library safe, and how to report a vulnerability."
            />
          </ul>
        </div>
      </div>
    </main>
  );
}
