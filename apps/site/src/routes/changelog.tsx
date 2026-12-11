import * as stylex from "@stylexjs/stylex";
import { paintColor } from "@inkling/ui/tokens.stylex";
import { createFileRoute } from "@tanstack/react-router";
import { useRef } from "react";
import changes from "virtual:recent-history";
import { site } from "../landing/site.stylex.ts";
import { column } from "../landing/type.ts";
import { reveal, useReveal } from "../landing/scrollMotion.ts";
import { repository } from "../layout/links.ts";
import { seo } from "../layout/seo.ts";
import { pose } from "../pages/LiveBlot.tsx";
import { PageTop, pageStyles } from "../pages/PageTop.tsx";
import { useTextReveal } from "../pages/motion.ts";

export const Route = createFileRoute("/changelog")({
  head: () =>
    seo({
      title: "What’s new · inkling",
      description: "New features, fixes and performance changes in inkling.",
      path: "/changelog",
    }),
  component: Changelog,
});

const days = new Map<string, typeof changes>();
for (const change of changes) {
  const rows = days.get(change.date);
  if (rows) rows.push(change);
  else days.set(change.date, [change]);
}
const month = new Intl.DateTimeFormat("en-US", { month: "short", timeZone: "UTC" });

function Day({ date, rows }: { date: string; rows: typeof changes }) {
  const [ref, shown] = useReveal<HTMLElement>();
  const when = new Date(`${date}T12:00:00Z`);
  return (
    <section ref={ref} {...stylex.props(styles.day, reveal.hidden, shown && reveal.shown)}>
      <h2 {...stylex.props(styles.date)}>
        <b>{when.getUTCDate()}</b>
        <span {...stylex.props(styles.month)}>{month.format(when)}</span>
      </h2>
      <ol {...stylex.props(styles.rows)}>
        {rows.map((row) => (
          <li key={row.id} {...stylex.props(styles.row)}>
            <span {...stylex.props(styles.kind, styles[row.kind])}>{row.kind}</span>
            {row.pr ? (
              <a
                target="_blank"
                rel="noreferrer"
                href={`${repository}/pull/${row.pr}`}
                {...stylex.props(styles.text, styles.link)}
              >
                {row.text}
              </a>
            ) : (
              <p {...stylex.props(styles.text)}>{row.text}</p>
            )}
          </li>
        ))}
      </ol>
    </section>
  );
}

function Changelog() {
  const ref = useRef<HTMLElement>(null);
  useTextReveal(ref);
  return (
    <main id="main" tabIndex={-1} ref={ref} {...stylex.props(pageStyles.main)}>
      <PageTop
        title="What’s"
        accent="new."
        text="The latest changes to the app, straight from its history on GitHub."
        mood={pose.busy}
      />
      <div {...stylex.props(styles.log)}>
        <div {...stylex.props(column.wrap)}>
          {Array.from(days, ([date, rows]) => (
            <Day key={date} date={date} rows={rows} />
          ))}
          {!changes.length && (
            <p>
              Recent changes are available in{" "}
              <a href={`${repository}/commits/main`}>inkling’s GitHub history</a>.
            </p>
          )}
        </div>
      </div>
    </main>
  );
}

const narrow = "@media (max-width: 700px)";
const styles = stylex.create({
  log: { padding: "28px 0 130px", backgroundColor: paintColor.paper },
  day: {
    display: "grid",
    gridTemplateColumns: { default: "minmax(150px, 230px) minmax(0,1fr)", [narrow]: "1fr" },
    gap: { default: "36px", [narrow]: "14px" },
    paddingBlock: { default: "40px", [narrow]: "30px" },
    borderTop: `1px solid ${paintColor.ink12}`,
  },
  date: {
    position: { default: "sticky", [narrow]: "static" },
    top: "104px",
    alignSelf: "start",
    display: "flex",
    alignItems: "baseline",
    gap: "12px",
    margin: 0,
    fontSize: "clamp(64px,8vw,124px)",
    lineHeight: 0.85,
    letterSpacing: "-0.06em",
    fontWeight: 850,
  },
  month: {
    color: paintColor.copper,
    fontFamily: site.serif,
    fontStyle: "italic",
    fontWeight: 500,
    fontSize: "clamp(22px,2.4vw,34px)",
    letterSpacing: "-0.02em",
  },
  rows: { display: "grid", margin: 0, padding: 0, listStyle: "none" },
  row: {
    display: "grid",
    gridTemplateColumns: { default: "84px minmax(0,1fr)", [narrow]: "1fr" },
    gap: { default: "22px", [narrow]: "8px" },
    alignItems: "baseline",
    paddingBlock: "17px",
    borderBottom: { default: `1px solid ${paintColor.ink12}`, ":last-child": "none" },
  },
  kind: {
    padding: { default: "5px 0", [narrow]: "5px 12px" },
    justifySelf: { default: "stretch", [narrow]: "start" },
    borderRadius: "99px",
    fontFamily: site.mono,
    fontWeight: 600,
    fontSize: "11px",
    letterSpacing: "0.1em",
    textAlign: "center",
    textTransform: "uppercase",
  },
  New: { backgroundColor: paintColor.lavender },
  Fixed: { backgroundColor: paintColor.peach },
  Faster: { backgroundColor: paintColor.ochre },
  text: {
    margin: 0,
    fontSize: "clamp(17px,1.5vw,21px)",
    lineHeight: 1.4,
    letterSpacing: "-0.015em",
    fontWeight: 560,
  },
  link: {
    color: { default: paintColor.ink, ":hover": paintColor.cobalt },
    textDecoration: "none",
    backgroundImage: "linear-gradient(currentColor,currentColor)",
    backgroundPosition: "0 100%",
    backgroundRepeat: "no-repeat",
    backgroundSize: { default: "0 1.5px", ":hover": "100% 1.5px" },
    transition: `background-size .5s ${site.ease}, color .3s`,
  },
});
