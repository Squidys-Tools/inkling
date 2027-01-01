import * as stylex from "@stylexjs/stylex";
import { paintColor } from "../tokens.stylex.ts";
import { ArrowRightIcon, ArrowUpRightIcon, Icon } from "inkling-ui/icons";
import { createFileRoute } from "@tanstack/react-router";
import { useRef } from "react";
import releases from "virtual:recent-history";
import { site } from "../landing/site.stylex.ts";
import { column } from "../landing/type.ts";
import { repository } from "../layout/links.ts";
import { seo } from "../layout/seo.ts";
import { pose } from "../pages/LiveBlot.tsx";
import { PageTop, pageStyles } from "../pages/PageTop.tsx";
import { useTextReveal } from "../pages/motion.ts";

export const Route = createFileRoute("/changelog/$version")({
  head: ({ params }) =>
    seo({
      title: `inkling v${params.version} · What’s new`,
      description: `Release notes for inkling v${params.version}.`,
      path: `/changelog/${params.version}`,
    }),
  component: ChangelogVersion,
});

function ChangelogVersion() {
  const { version } = Route.useParams();
  const ref = useRef<HTMLElement>(null);
  useTextReveal(ref);
  const release = releases.find((entry) => entry.version === version);

  return (
    <main id="main" tabIndex={-1} ref={ref} {...stylex.props(pageStyles.main)}>
      <PageTop title="inkling" accent={`v${version}`} mood={pose.busy} />
      <div {...stylex.props(styles.log)}>
        <div {...stylex.props(column.wrap)}>
          <div {...stylex.props(styles.nav)}>
            <a href="/changelog" {...stylex.props(styles.navLink)}>
              <Icon
                icon={ArrowRightIcon}
                size={14}
                strokeWidth={2.4}
                aria-hidden="true"
                {...stylex.props(styles.backArrow)}
              />
              <span>All versions</span>
            </a>
            <a href="/download" {...stylex.props(styles.navLink)}>
              Download
            </a>
            <a
              href={`${repository}/releases/tag/v${encodeURIComponent(version)}`}
              target="_blank"
              rel="noreferrer"
              {...stylex.props(styles.navLink)}
            >
              <span>GitHub release</span>
              <Icon icon={ArrowUpRightIcon} size={13} strokeWidth={2.4} aria-hidden="true" />
            </a>
          </div>
          {release ? (
            <ol {...stylex.props(styles.rows)}>
              {release.items.map((item) => (
                <li
                  key={`${release.version}-${item.kind}-${item.text}`}
                  {...stylex.props(styles.row)}
                >
                  <span {...stylex.props(styles.kind, styles[item.kind])}>{item.kind}</span>
                  <p {...stylex.props(styles.text)}>{item.text}</p>
                </li>
              ))}
            </ol>
          ) : (
            <p {...stylex.props(styles.missing)}>
              No release notes found for v{version}.{" "}
              <a href="/changelog" {...stylex.props(styles.navLink)}>
                Browse all versions
              </a>
              .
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
  nav: {
    display: "flex",
    flexWrap: "wrap",
    gap: "24px",
    paddingBottom: "28px",
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: paintColor.ink12,
  },
  navLink: {
    display: "inline-flex",
    alignItems: "center",
    gap: "5px",
    color: { default: paintColor.ink, ":hover": paintColor.cobalt },
    fontSize: "14px",
    fontWeight: 550,
    textUnderlineOffset: "4px",
    textDecorationColor: { default: paintColor.ink22, ":hover": "currentColor" },
  },
  backArrow: { transform: "rotate(180deg)" },
  rows: { display: "grid", margin: 0, padding: 0, listStyle: "none" },
  row: {
    display: "grid",
    gridTemplateColumns: { default: "84px minmax(0,1fr)", [narrow]: "1fr" },
    gap: { default: "22px", [narrow]: "8px" },
    alignItems: "baseline",
    paddingBlock: "22px",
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
  missing: {
    marginTop: "28px",
    fontSize: "17px",
    lineHeight: 1.5,
  },
});
