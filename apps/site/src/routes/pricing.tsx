import * as stylex from "@stylexjs/stylex";
import { createFileRoute } from "@tanstack/react-router";
import { ArrowRightIcon, CheckIcon, DownloadIcon, Icon, MinusIcon } from "inkling-ui/icons";
import { Fragment, type ReactNode, useRef, useState } from "react";
import { downloadColor as d, paintColor as c } from "../tokens.stylex.ts";
import { media, site } from "../landing/site.stylex.ts";
import { column } from "../landing/type.ts";
import { reveal, useReveal } from "../landing/scrollMotion.ts";
import { seo } from "../layout/seo.ts";
import { Choice } from "../pages/Choice.tsx";
import { chapter, links, paper } from "../pages/editorial.ts";
const narrow = "@media (max-width: 820px)";
import { pose } from "../pages/LiveBlot.tsx";
import { PaintedTop } from "../pages/PaintedTop.tsx";
import { pageStyles } from "../pages/PageTop.tsx";
import { useTextReveal } from "../pages/motion.ts";

export const Route = createFileRoute("/pricing")({
  head: () =>
    seo({
      title: "Pricing · inkling",
      description:
        "The inkling desktop app is free and open source. Inkling Cloud adds sync, web access and shared Piles and Trails for $4 a month or $39 a year. Invite-only beta, nothing charged yet.",
      path: "/pricing",
    }),
  component: Pricing,
});

type Period = "monthly" | "yearly";

const periods = [
  { key: "monthly", label: "Monthly" },
  { key: "yearly", label: "Yearly" },
] as const;

const cloudRate = {
  monthly: { price: "$4", unit: "a month", aside: "Billed monthly", founder: "$3 a month" },
  yearly: {
    price: "$39",
    unit: "a year",
    aside: "Works out to $3.25 a month",
    founder: "$29 a year",
  },
} satisfies Record<Period, { price: string; unit: string; aside: string; founder: string }>;

// A cell in the comparison: included, not included, or a few words.
type Cell = boolean | string;
const compare: { group: string; rows: [string, Cell, Cell, Cell][] }[] = [
  {
    group: "The app",
    rows: [
      ["Desktop app for Windows, macOS and Linux", true, true, true],
      ["Unlimited local library", true, true, true],
      ["Offline search, OCR and Trails", true, true, true],
      ["Browser extension and local MCP server", true, true, true],
      ["Open source, MIT licensed", true, true, true],
    ],
  },
  {
    group: "Cloud",
    rows: [
      ["Encrypted storage", false, "15 GB", "Planned"],
      ["Sync across your computers", false, true, "Planned"],
      ["Your library at app.getinkling.dev", false, true, "Planned"],
      ["Managed or Zero-Knowledge E2EE", false, true, "Planned"],
    ],
  },
  {
    group: "Sharing",
    rows: [
      ["Read-only shared Piles and Trails", false, true, "Planned"],
      ["Piles you edit together", false, false, "Planned"],
      ["Roles and single sign-on", false, false, "Planned"],
    ],
  },
  {
    group: "Where it lives",
    rows: [
      ["Storage", "Your computer", "Americas. Europe and Asia-Pacific later", "Planned"],
      ["Price", "$0", "$4 a month or $39 a year", "Not set"],
    ],
  },
];

const questions = [
  [
    "Is the desktop app really free?",
    "Yes. It is MIT licensed, needs no account, and has no limit on how much you keep. Cloud is the only part that costs anything.",
  ],
  [
    "What does the beta cost?",
    "Nothing. Billing is not switched on yet. Beta founders will pay $3 a month or $29 a year once it is.",
  ],
  [
    "What happens if I leave Cloud?",
    "Sync stops. The library on each of your computers stays where it is, as a SQLite database and a folder of files you can open without us.",
  ],
] as const;

const swap = stylex.keyframes({ from: { opacity: 0, transform: "translateY(8px)" } });

const s = stylex.create({
  hint: {
    marginTop: "14px",
    marginBottom: 0,
    fontSize: "14px",
    fontWeight: 500,
    color: c.cream72,
    textShadow: `0 2px 10px ${d.metaShadow}`,
  },
  chooser: { marginTop: "clamp(26px, 4svh, 42px)" },

  // The rate sheet: a printed list of three, under one ink rule, parted by hairlines.
  sheet: {
    display: "grid",
    gridTemplateColumns: { default: "repeat(3, minmax(0, 1fr))", [narrow]: "1fr" },
    gridTemplateRows: { default: "repeat(6, auto)", [narrow]: "none" },
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: c.ink,
  },
  plan: {
    display: { default: "grid", [narrow]: "flex" },
    flexDirection: "column",
    gridRow: { default: "span 6", [narrow]: "auto" },
    gridTemplateRows: { default: "subgrid", [narrow]: "none" },
    rowGap: "0",
    position: "relative",
    paddingTop: "32px",
    paddingBottom: { default: "36px", [narrow]: "40px" },
    paddingInline: { default: "clamp(20px, 2.6vw, 36px)", [narrow]: 0 },
    borderLeftWidth: { default: "1px", [narrow]: 0 },
    borderLeftStyle: "solid",
    borderLeftColor: c.ink12,
    borderBottomWidth: { default: 0, [narrow]: "1px" },
    borderBottomStyle: "solid",
    borderBottomColor: c.ink12,
  },
  first: { borderLeftWidth: 0, paddingLeft: 0 },
  // Cloud is the one people compare, so it sits on a slip of lighter paper with a copper edge.
  featured: {
    backgroundColor: c.cream,
    paddingInline: { default: "clamp(20px, 2.6vw, 36px)", [narrow]: "22px" },
    borderLeftWidth: 0,
    borderBottomWidth: 0,
    borderBottomLeftRadius: "18px",
    borderBottomRightRadius: "18px",
    boxShadow: { default: `0 0 0 1px ${c.ink07}`, [narrow]: "none" },
    marginBottom: { default: 0, [narrow]: "8px" },
    "::before": {
      content: "''",
      position: "absolute",
      top: "-1px",
      left: 0,
      right: 0,
      height: "2px",
      backgroundColor: c.copper,
    },
  },
  last: { paddingRight: 0 },
  number: {
    fontFamily: site.mono,
    fontSize: "12px",
    letterSpacing: "0.14em",
    color: c.copper,
  },
  head: { display: "flex", flexDirection: "column", gap: "10px", paddingBottom: "26px" },
  name: {
    margin: 0,
    fontSize: "clamp(26px, 2.4vw, 32px)",
    fontWeight: 800,
    letterSpacing: "-0.04em",
    lineHeight: 1.05,
  },
  line: { margin: 0, maxWidth: "30ch", fontSize: "15.5px", lineHeight: 1.5, color: c.ink64 },
  priceRow: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "baseline",
    columnGap: "12px",
    rowGap: "4px",
    paddingBottom: "8px",
  },
  price: {
    fontSize: "clamp(56px, 5.6vw, 80px)",
    fontWeight: 850,
    letterSpacing: "-0.06em",
    lineHeight: 0.9,
    fontVariantNumeric: "tabular-nums",
  },
  unit: {
    fontFamily: site.serif,
    fontStyle: "italic",
    fontWeight: 500,
    fontSize: "21px",
    letterSpacing: "-0.01em",
    color: c.ink64,
  },
  soon: {
    fontFamily: site.serif,
    fontStyle: "italic",
    fontWeight: 500,
    fontSize: "clamp(34px, 3.4vw, 46px)",
    letterSpacing: "-0.03em",
    lineHeight: 1.05,
    color: c.ink60,
  },
  note: {
    margin: 0,
    paddingBottom: "24px",
    fontSize: "14px",
    lineHeight: 1.5,
    color: c.ink64,
  },
  founder: {
    display: "block",
    marginTop: "6px",
    color: c.ink,
  },
  founderRate: { fontWeight: 650 },
  action: { display: "flex", alignItems: "flex-start", paddingBottom: "28px" },
  button: { gap: "10px", height: "48px", paddingInline: "22px", fontSize: "14.5px" },
  list: {
    display: "grid",
    alignContent: "start",
    marginBlock: 0,
    marginInline: 0,
    padding: 0,
    listStyleType: "none",
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: c.ink12,
  },
  item: {
    display: "grid",
    gridTemplateColumns: "18px minmax(0, 1fr)",
    columnGap: "10px",
    alignItems: "baseline",
    paddingBlock: "11px",
    fontSize: "15px",
    lineHeight: 1.45,
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.ink07,
  },
  tick: { color: c.copper, transform: "translateY(2px)" },
  quiet: { color: c.ink22, transform: "translateY(2px)" },
  everything: { fontWeight: 650 },
  foot: {
    display: "flex",
    flexDirection: "column",
    gap: "12px",
    paddingTop: "24px",
    fontSize: "13.5px",
    lineHeight: 1.5,
    color: c.ink64,
  },
  footText: { margin: 0, maxWidth: "36ch" },
  footLinks: { display: "flex", flexWrap: "wrap", columnGap: "20px", rowGap: "8px" },
  small: { fontSize: "14px" },
  change: {
    animationName: { default: swap, [media.reduced]: "none" },
    animationDuration: ".38s",
    animationTimingFunction: site.ease,
    animationFillMode: "both",
  },

  // The comparison, set like a printed table: hairlines only, no fills.
  compare: { paddingTop: { default: "clamp(88px, 10vw, 140px)", [narrow]: "72px" } },
  scroller: {
    overflowX: "auto",
    marginInline: { default: 0, [media.phone]: "-24px" },
    paddingInline: { default: 0, [media.phone]: "24px" },
  },
  table: {
    width: "100%",
    minWidth: "680px",
    borderCollapse: "collapse",
    fontSize: "15px",
    lineHeight: 1.45,
  },
  th: {
    paddingTop: "0",
    paddingBottom: "16px",
    paddingInline: "12px",
    textAlign: "left",
    verticalAlign: "bottom",
    fontSize: "15px",
    fontWeight: 750,
    letterSpacing: "-0.02em",
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.ink,
  },
  featureHead: { width: "40%", paddingLeft: 0 },
  groupCell: {
    paddingTop: "34px",
    paddingBottom: "10px",
    paddingInline: 0,
    textAlign: "left",
    fontFamily: site.mono,
    fontSize: "11.5px",
    fontWeight: 400,
    letterSpacing: "0.14em",
    textTransform: "uppercase",
    color: c.copper,
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.ink12,
  },
  rowHead: {
    paddingBlock: "13px",
    paddingRight: "12px",
    paddingLeft: 0,
    textAlign: "left",
    fontWeight: 500,
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.ink12,
  },
  td: {
    paddingBlock: "13px",
    paddingInline: "12px",
    verticalAlign: "top",
    color: c.ink76,
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.ink12,
  },
  planned: { color: c.ink60, fontFamily: site.serif, fontStyle: "italic" },
  hidden: {
    position: "absolute",
    width: "1px",
    height: "1px",
    overflow: "hidden",
    clipPath: "inset(50%)",
    whiteSpace: "nowrap",
  },

  // A few plain questions, each on its own hairline.
  questions: {
    display: "grid",
    marginTop: { default: "clamp(80px, 9vw, 120px)", [narrow]: "64px" },
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: c.ink12,
  },
  question: {
    display: "grid",
    gridTemplateColumns: { default: "minmax(200px, 320px) minmax(0, 1fr)", [narrow]: "1fr" },
    columnGap: "64px",
    rowGap: "8px",
    paddingBlock: "28px",
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.ink12,
  },
  ask: {
    margin: 0,
    fontSize: "19px",
    fontWeight: 700,
    letterSpacing: "-0.02em",
    lineHeight: 1.3,
  },
  answer: {
    margin: 0,
    maxWidth: "58ch",
    fontSize: "17px",
    lineHeight: 1.6,
    color: c.ink76,
    textWrap: "pretty",
  },
  arrow: {
    transform: { default: null, [stylex.when.ancestor(":hover")]: "translateX(3px)" },
    transition: { default: `transform .35s ${site.ease}`, [media.reduced]: "none" },
  },
});

function Tick({ on }: { on: boolean }) {
  return (
    <Icon
      icon={on ? CheckIcon : MinusIcon}
      size={15}
      strokeWidth={on ? 2.6 : 2.2}
      aria-hidden="true"
      {...stylex.props(on ? s.tick : s.quiet)}
    />
  );
}

function Value({ cell }: { cell: Cell }) {
  if (typeof cell === "string") {
    return cell === "Planned" || cell === "Not set" ? (
      <span {...stylex.props(s.planned)}>{cell}</span>
    ) : (
      <>{cell}</>
    );
  }
  return (
    <>
      <Tick on={cell} />
      <span {...stylex.props(s.hidden)}>{cell ? "Included" : "Not included"}</span>
    </>
  );
}

function Items({ items, lead }: { items: readonly string[]; lead?: string }) {
  return (
    <ul {...stylex.props(s.list)}>
      {lead && (
        <li {...stylex.props(s.item)}>
          <Tick on />
          <span {...stylex.props(s.everything)}>{lead}</span>
        </li>
      )}
      {items.map((item) => (
        <li key={item} {...stylex.props(s.item)}>
          <Tick on />
          <span>{item}</span>
        </li>
      ))}
    </ul>
  );
}

function Plan({
  number,
  name,
  line,
  price,
  note,
  action,
  list,
  foot,
  style,
}: {
  number: string;
  name: string;
  line: string;
  price: ReactNode;
  note: ReactNode;
  action: ReactNode;
  list: ReactNode;
  foot?: ReactNode;
  style?: stylex.StyleXStyles;
}) {
  return (
    <article {...stylex.props(s.plan, style)}>
      <div {...stylex.props(s.head)}>
        <span {...stylex.props(s.number)}>{number}</span>
        <h3 {...stylex.props(s.name)}>{name}</h3>
        <p {...stylex.props(s.line)}>{line}</p>
      </div>
      <div {...stylex.props(s.priceRow)}>{price}</div>
      <div {...stylex.props(s.note)}>{note}</div>
      <div {...stylex.props(s.action)}>{action}</div>
      {list}
      <div {...stylex.props(s.foot)}>{foot}</div>
    </article>
  );
}

function Pricing() {
  const ref = useRef<HTMLElement>(null);
  useTextReveal(ref);
  const [period, setPeriod] = useState<Period>("yearly");
  const [sheetRef, sheetShown] = useReveal<HTMLDivElement>();
  const [tableRef, tableShown] = useReveal<HTMLDivElement>();
  const rate = cloudRate[period];

  return (
    <main id="main" tabIndex={-1} ref={ref} {...stylex.props(pageStyles.main)}>
      <PaintedTop
        art="hills"
        portrait
        mood={pose.curious}
        title="Free on your desk."
        accent="Cloud if you want sync."
        long
      >
        <div {...stylex.props(s.chooser)}>
          <Choice label="Billing period" options={periods} value={period} onChange={setPeriod} />
        </div>
        <p {...stylex.props(s.hint)}>
          {period === "yearly" ? "Yearly saves $9 on Cloud." : "Yearly would save $9 on Cloud."}{" "}
          Prices in US dollars.
        </p>
      </PaintedTop>

      <div {...stylex.props(paper.section)}>
        <div {...stylex.props(column.wrap)}>
          <div {...stylex.props(paper.opening)}>
            <p {...stylex.props(paper.kicker)}>Rates</p>
            <p {...stylex.props(paper.lede)}>
              The app is free and stays free.{" "}
              <span {...stylex.props(paper.ledeSoft)}>
                You pay only if you want your library on more than one computer.
              </span>
            </p>
          </div>

          <div
            ref={sheetRef}
            {...stylex.props(s.sheet, reveal.hidden, sheetShown && reveal.shown)}
          >
            <Plan
              number="01"
              name="Local"
              line="The whole desktop app, on your own computer."
              style={s.first}
              price={
                <>
                  <span {...stylex.props(s.price)}>$0</span>
                  <span {...stylex.props(s.unit)}>forever</span>
                </>
              }
              note="No account. No limits. MIT licensed."
              action={
                <a
                  href="/download"
                  {...stylex.props(stylex.defaultMarker(), pageStyles.button, s.button)}
                >
                  <Icon icon={DownloadIcon} size={15} strokeWidth={2.6} aria-hidden="true" />
                  <span>Download</span>
                </a>
              }
              list={
                <Items
                  items={[
                    "Windows, macOS and Linux",
                    "Unlimited local library",
                    "Offline search, OCR and Trails",
                    "Browser extension and local MCP server",
                  ]}
                />
              }
              foot={
                <div {...stylex.props(s.footLinks)}>
                  <a href="/legal/open-source" {...stylex.props(links.inline, s.small)}>
                    Read the license
                  </a>
                </div>
              }
            />

            <Plan
              number="02"
              name="Inkling Cloud"
              line="Sync, web access and sharing, on top of everything in Local."
              style={s.featured}
              price={
                <>
                  <span key={`${period}-price`} {...stylex.props(s.price, s.change)}>
                    {rate.price}
                  </span>
                  <span key={`${period}-unit`} {...stylex.props(s.unit, s.change)}>
                    {rate.unit}
                  </span>
                </>
              }
              note={
                <>
                  <span key={`${period}-aside`} {...stylex.props(s.change)}>
                    {rate.aside}
                  </span>
                  <span {...stylex.props(s.founder)}>
                    Beta founder rate{" "}
                    <b key={`${period}-founder`} {...stylex.props(s.founderRate, s.change)}>
                      {rate.founder}
                    </b>
                  </span>
                </>
              }
              action={
                <a
                  href="/cloud"
                  {...stylex.props(stylex.defaultMarker(), pageStyles.button, s.button)}
                >
                  <span>How Cloud works</span>
                  <Icon
                    icon={ArrowRightIcon}
                    size={15}
                    strokeWidth={2.6}
                    aria-hidden="true"
                    {...stylex.props(s.arrow)}
                  />
                </a>
              }
              list={
                <Items
                  lead="Everything in Local"
                  items={[
                    "15 GB of encrypted storage",
                    "Sync across your computers",
                    "Your library at app.getinkling.dev",
                    "Managed or Zero-Knowledge E2EE",
                    "Read-only shared Piles and Trails, keyed in the link",
                    "Americas region, with Europe and Asia-Pacific to come",
                  ]}
                />
              }
              foot={
                <>
                  <p {...stylex.props(s.footText)}>
                    Invite-only beta. Billing is not switched on yet, so nothing is charged.
                  </p>
                  <div {...stylex.props(s.footLinks)}>
                    <a href="/security" {...stylex.props(links.inline, s.small)}>
                      Security
                    </a>
                    <a href="/legal/terms" {...stylex.props(links.inline, s.small)}>
                      Terms
                    </a>
                  </div>
                </>
              }
            />

            <Plan
              number="03"
              name="Inkling Team"
              line="For people who keep a library together."
              style={s.last}
              price={<span {...stylex.props(s.soon)}>Coming soon</span>}
              note="Not ready yet. This page will say so when it is."
              action={null}
              list={
                <Items
                  items={[
                    "Piles you share and edit together",
                    "Roles and permissions",
                    "Single sign-on (SSO)",
                  ]}
                />
              }
            />
          </div>

          <section aria-labelledby="compare-title" {...stylex.props(s.compare)}>
            <div {...stylex.props(paper.opening)}>
              <p {...stylex.props(paper.kicker)}>Side by side</p>
              <h2 id="compare-title" {...stylex.props(paper.lede)}>
                What each one <em {...stylex.props(chapter.accent)}>includes.</em>
              </h2>
            </div>
            <div
              ref={tableRef}
              {...stylex.props(s.scroller, reveal.hidden, tableShown && reveal.shown)}
            >
              <table {...stylex.props(s.table)}>
                <thead>
                  <tr>
                    <th scope="col" {...stylex.props(s.th, s.featureHead)}>
                      <span {...stylex.props(s.hidden)}>Feature</span>
                    </th>
                    <th scope="col" {...stylex.props(s.th)}>
                      Local
                    </th>
                    <th scope="col" {...stylex.props(s.th)}>
                      Inkling Cloud
                    </th>
                    <th scope="col" {...stylex.props(s.th)}>
                      Inkling Team
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {compare.map(({ group, rows }) => (
                    <Fragment key={group}>
                      <tr>
                        <th scope="colgroup" colSpan={4} {...stylex.props(s.groupCell)}>
                          {group}
                        </th>
                      </tr>
                      {rows.map(([feature, local, cloud, team]) => (
                        <tr key={feature}>
                          <th scope="row" {...stylex.props(s.rowHead)}>
                            {feature}
                          </th>
                          <td {...stylex.props(s.td)}>
                            <Value cell={local} />
                          </td>
                          <td {...stylex.props(s.td)}>
                            <Value cell={cloud} />
                          </td>
                          <td {...stylex.props(s.td)}>
                            <Value cell={team} />
                          </td>
                        </tr>
                      ))}
                    </Fragment>
                  ))}
                </tbody>
              </table>
            </div>
          </section>

          <section aria-label="Questions about pricing" {...stylex.props(s.questions)}>
            {questions.map(([ask, answer]) => (
              <div key={ask} {...stylex.props(s.question)}>
                <h3 {...stylex.props(s.ask)}>{ask}</h3>
                <p {...stylex.props(s.answer)}>{answer}</p>
              </div>
            ))}
          </section>
        </div>
      </div>
    </main>
  );
}
