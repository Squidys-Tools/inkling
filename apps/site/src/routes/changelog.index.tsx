import * as stylex from "@stylexjs/stylex";
import { paintColor } from "../tokens.stylex.ts";
import { createFileRoute } from "@tanstack/react-router";
import { useRef } from "react";
import releases from "virtual:recent-history";
import { site } from "../landing/site.stylex.ts";
import { column } from "../landing/type.ts";
import { reveal, useReveal } from "../landing/scrollMotion.ts";
import { repository } from "../layout/links.ts";
import { seo } from "../layout/seo.ts";
import { pose } from "../pages/LiveBlot.tsx";
import { PageTop, pageStyles } from "../pages/PageTop.tsx";
import { useTextReveal } from "../pages/motion.ts";

export const Route = createFileRoute("/changelog/")({
  head: () =>
    seo({
      title: "What’s new · inkling",
      description: "Stable release notes for inkling.",
      path: "/changelog",
    }),
  component: ChangelogIndex,
});

function VersionRow({ release }: { release: (typeof releases)[number] }) {
  const [ref, shown] = useReveal<HTMLElement>();
  const href = `/changelog/${encodeURIComponent(release.version)}`;
  return (
    <section ref={ref} {...stylex.props(styles.release, reveal.hidden, shown && reveal.shown)}>
      <h2 {...stylex.props(styles.version)}>
        <a href={href} {...stylex.props(styles.versionLink)}>
          <span {...stylex.props(styles.prefix)}>v</span>
          <b>{release.version}</b>
        </a>
      </h2>
      <ol {...stylex.props(styles.rows)}>
        {release.items.map((item, idx) => (
          <li key={`${release.version}-${idx}`} {...stylex.props(styles.row)}>
            <span {...stylex.props(styles.kind, styles[item.kind])}>{item.kind}</span>
            <a href={href} {...stylex.props(styles.text, styles.link)}>
              {item.text}
            </a>
          </li>
        ))}
      </ol>
    </section>
  );
}

function ChangelogIndex() {
  const ref = useRef<HTMLElement>(null);
  useTextReveal(ref);
  return (
    <main id="main" tabIndex={-1} ref={ref} {...stylex.props(pageStyles.main)}>
      <PageTop title="What’s" accent="new." mood={pose.busy} />
      <div {...stylex.props(styles.log)}>
        <div {...stylex.props(column.wrap)}>
          {releases.map((release) => (
            <VersionRow key={release.version} release={release} />
          ))}
          {!releases.length && (
            <p>
              Release notes are available on{" "}
              <a href={`${repository}/releases`}>inkling’s GitHub releases</a>.
            </p>
          )}
        </div>
      </div>
    </main>
  );
}

const narrow = "@media (max-width: 700px)";
const styles = stylex.create({
  log: { boxSizing: "border-box", minHeight: "52svh", padding: "48px 0 120px", backgroundColor: paintColor.paper },
  release: {
    display: "grid",
    gridTemplateColumns: { default: "minmax(180px, 260px) minmax(0,1fr)", [narrow]: "1fr" },
    gap: { default: "36px", [narrow]: "14px" },
    paddingBlock: { default: "44px", [narrow]: "30px" },
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: paintColor.ink12,
  },
  version: {
    position: { default: "sticky", [narrow]: "static" },
    top: "104px",
    alignSelf: "start",
    margin: 0,
    fontSize: "clamp(52px,6.2vw,88px)",
    lineHeight: 0.9,
    letterSpacing: "-0.055em",
    fontWeight: 850,
  },
  versionLink: {
    display: "inline-flex",
    alignItems: "baseline",
    color: { default: paintColor.ink, ":hover": paintColor.cobalt },
    textDecoration: "none",
    transition: "color .25s",
  },
  prefix: {
    color: paintColor.copper,
    fontFamily: site.serif,
    fontStyle: "italic",
    fontWeight: 500,
    fontSize: "0.52em",
    marginRight: "2px",
  },
  rows: { display: "grid", margin: 0, padding: 0, listStyle: "none" },
  row: {
    display: "grid",
    gridTemplateColumns: { default: "84px minmax(0,1fr)", [narrow]: "1fr" },
    gap: { default: "22px", [narrow]: "8px" },
    alignItems: "baseline",
    paddingBlock: "17px",
    borderBottomWidth: { default: "1px", ":last-child": 0 },
    borderBottomStyle: "solid",
    borderBottomColor: paintColor.ink12,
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
