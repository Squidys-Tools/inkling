import * as stylex from "@stylexjs/stylex";
import { ChevronDownIcon, Icon, LinkIcon, ShieldCheckIcon } from "inkling-ui/icons";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { paintColor as c } from "../tokens.stylex.ts";
import { media, site } from "../landing/site.stylex.ts";
import { column } from "../landing/type.ts";
import { pose } from "./LiveBlot.tsx";
import { PageTop, pageStyles } from "./PageTop.tsx";
import { type LegalSlug, legalDocument, legalDocuments } from "./legalDocuments.ts";
import {
  type Block,
  type Section,
  clauseId,
  inlineToken,
  linkParts,
  parseLegal,
  resolveLink,
} from "./legalMarkdown.ts";
import { keepInRail, stepLinks, useCurrentSection } from "./legalNav.ts";
import { useTextReveal } from "./motion.ts";

// ---------------------------------------------------------------------------------------------
// Inline Markdown
// ---------------------------------------------------------------------------------------------

function Inline({ text }: { text: string }) {
  const out: ReactNode[] = [];
  let last = 0;
  let key = 0;
  for (const match of text.matchAll(inlineToken)) {
    const at = match.index ?? 0;
    if (at > last) out.push(text.slice(last, at));
    const [whole, code, bold, italic, link] = match;
    if (code) {
      const inner = code.slice(1, -1);
      // The repository addresses in the documents are written bare; they still deserve a link.
      out.push(
        inner.startsWith("github.com/") ? (
          <a
            key={key++}
            href={`https://${inner}`}
            target="_blank"
            rel="noreferrer"
            {...stylex.props(read.link)}
          >
            <code {...stylex.props(read.code)}>{inner}</code>
          </a>
        ) : (
          <code key={key++} {...stylex.props(read.code)}>
            {inner}
          </code>
        ),
      );
    } else if (bold) {
      out.push(
        <strong key={key++} {...stylex.props(read.strong)}>
          <Inline text={bold.slice(2, -2)} />
        </strong>,
      );
    } else if (italic) {
      out.push(
        <em key={key++}>
          <Inline text={italic.slice(1, -1)} />
        </em>,
      );
    } else if (link) {
      const split = linkParts.exec(link)!;
      const target = resolveLink(split[2]!);
      out.push(
        <a
          key={key++}
          href={target.href}
          target={target.external ? "_blank" : undefined}
          rel={target.external ? "noreferrer" : undefined}
          {...stylex.props(read.link)}
        >
          <Inline text={split[1]!} />
        </a>,
      );
    }
    last = at + whole.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return <>{out}</>;
}

// ---------------------------------------------------------------------------------------------
// Blocks
// ---------------------------------------------------------------------------------------------

function Dash() {
  return <span aria-hidden="true" {...stylex.props(read.dash)} />;
}

function BlockView({ block }: { block: Block }) {
  switch (block.kind) {
    case "paragraph":
      if (!block.clause) {
        return (
          <p {...stylex.props(read.paragraph)}>
            <Inline text={block.text} />
          </p>
        );
      }
      return (
        <p id={clauseId(block.clause)} {...stylex.props(read.paragraph, read.clause)}>
          <a href={`#${clauseId(block.clause)}`} {...stylex.props(read.clauseNumber)}>
            {block.clause}
          </a>
          <span>
            <Inline text={block.text} />
          </span>
        </p>
      );
    case "letters":
      return (
        <ol {...stylex.props(read.letters)}>
          {block.items.map((item) => (
            <li key={item.mark} {...stylex.props(read.letter)}>
              <span aria-hidden="true" {...stylex.props(read.mark)}>
                {item.mark}
              </span>
              <span>
                <Inline text={item.text} />
              </span>
            </li>
          ))}
        </ol>
      );
    case "bullets":
      return (
        <ul {...stylex.props(read.bullets)}>
          {block.items.map((item) => (
            <li key={item} {...stylex.props(read.bullet)}>
              <Dash />
              <span>
                <Inline text={item} />
              </span>
            </li>
          ))}
        </ul>
      );
    case "numbers":
      return (
        <ol {...stylex.props(read.numbers)}>
          {block.items.map((item) => (
            <li key={item} {...stylex.props(read.numbered)}>
              <Inline text={item} />
            </li>
          ))}
        </ol>
      );
    case "table":
      return (
        <div {...stylex.props(read.tableWrap)}>
          <table {...stylex.props(read.table)}>
            <thead>
              <tr>
                {block.head.map((cell) => (
                  <th key={cell} scope="col" {...stylex.props(read.th)}>
                    <Inline text={cell.replace(/\*\*/g, "")} />
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {block.rows.map((row) => {
                const rowKey = row.join("|");
                return (
                  <tr key={rowKey}>
                    {block.head.map((header, i) => (
                      <td
                        key={`${rowKey}-${header}`}
                        {...stylex.props(read.td, i === 0 && read.firstCell)}
                      >
                        <Inline text={row[i] ?? ""} />
                      </td>
                    ))}
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      );
    case "quote":
      return (
        <blockquote {...stylex.props(read.quote)}>
          {block.paragraphs.map((text) => (
            <p key={text} {...stylex.props(read.quoteParagraph)}>
              <Inline text={text} />
            </p>
          ))}
        </blockquote>
      );
    case "subheading":
      return (
        <h3 id={block.id} {...stylex.props(read.subheading)}>
          <a href={`#${block.id}`} {...stylex.props(stylex.defaultMarker(), read.anchor)}>
            <Inline text={block.text} />
            <Icon
              icon={LinkIcon}
              size={14}
              strokeWidth={2.2}
              aria-hidden="true"
              {...stylex.props(read.linkIcon)}
            />
          </a>
        </h3>
      );
  }
}

// ---------------------------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------------------------

function Contents({
  sections,
  current,
  onPick,
}: {
  sections: Section[];
  current: string | null;
  onPick?: () => void;
}) {
  return (
    <ol {...stylex.props(rail.list)}>
      {sections.map((section) => (
        <li key={section.id}>
          <a
            href={`#${section.id}`}
            aria-current={current === section.id ? "location" : undefined}
            onClick={onPick}
            {...stylex.props(rail.link, rail.section, current === section.id && rail.active)}
          >
            <span {...stylex.props(rail.number)}>{section.number}</span>
            <span>{section.title}</span>
          </a>
        </li>
      ))}
    </ol>
  );
}

function blockKey(block: Block): string {
  switch (block.kind) {
    case "paragraph":
      return `p:${block.clause ?? ""}:${block.text}`;
    case "subheading":
      return `h:${block.id}`;
    case "letters":
      return `let:${block.items.map((item) => item.mark).join("|")}`;
    case "bullets":
      return `bul:${block.items.join("|")}`;
    case "numbers":
      return `num:${block.items.join("|")}`;
    case "table":
      return `t:${block.head.join("|")}:${block.rows.length}`;
    case "quote":
      return `q:${block.paragraphs.join("|")}`;
  }
}

export function LegalDocument({
  slug,
  extras,
  after,
}: {
  slug: LegalSlug;
  /** Content placed at the end of a numbered section, by its number. */
  extras?: Record<string, ReactNode>;
  /** Content under the whole document, across the page. */
  after?: ReactNode;
}) {
  const ref = useRef<HTMLElement>(null);
  useTextReveal(ref);
  const entry = legalDocument(slug);
  const doc = parseLegal(entry.source);
  const [ids] = useState(() => doc.sections.map((section) => section.id));
  const current = useCurrentSection(ids);
  const [contentsOpen, setContentsOpen] = useState(false);
  const aside = useRef<HTMLElement>(null);
  const wide = useRef<HTMLDivElement>(null);
  const summary = doc.sections.find((section) => !section.number);
  const numbered = doc.sections.filter((section) => section !== summary);
  const currentTitle = doc.sections.find((section) => section.id === current)?.title;

  useEffect(() => {
    const active = current
      ? (wide.current?.querySelector<HTMLElement>(`a[href="#${CSS.escape(current)}"]`) ?? null)
      : null;
    keepInRail(aside.current, active);
  }, [current]);

  return (
    <main id="main" tabIndex={-1} ref={ref} {...stylex.props(pageStyles.main)}>
      <PageTop title={entry.title} accent={entry.accent} mood={pose.calm} flush>
        <p {...stylex.props(read.meta)}>
          {doc.meta.map(({ label, value }, i) => (
            <span key={label}>
              {i > 0 && <span aria-hidden="true"> · </span>}
              {label} {value}
            </span>
          ))}
        </p>
      </PageTop>

      <div {...stylex.props(read.ground)}>
        <div {...stylex.props(column.wrap, read.layout)}>
          {/* oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- key events bubble from the rail's links; the aside itself is never a keyboard target. */}
          <aside
            ref={aside}
            aria-label="Legal documents"
            onKeyDown={stepLinks}
            {...stylex.props(rail.aside)}
          >
            <p {...stylex.props(rail.kicker)}>Legal</p>
            <ul {...stylex.props(rail.list, rail.documents)}>
              {legalDocuments.map((other) => (
                <li key={other.slug}>
                  <a
                    href={other.path}
                    aria-current={other.slug === slug ? "page" : undefined}
                    {...stylex.props(rail.link, rail.document, other.slug === slug && rail.active)}
                  >
                    {other.label}
                  </a>
                </li>
              ))}
            </ul>
            <a href="/security" {...stylex.props(rail.security)}>
              <Icon icon={ShieldCheckIcon} size={14} strokeWidth={2.2} aria-hidden="true" />
              <span>Security at inkling</span>
            </a>

            <div ref={wide} {...stylex.props(rail.wide)}>
              <p {...stylex.props(rail.kicker, rail.gap)}>On this page</p>
              <Contents sections={doc.sections} current={current} />
            </div>
            {/* On a phone the contents fold into one row that names where the reader is. */}
            <details
              open={contentsOpen}
              onToggle={(event) => setContentsOpen(event.currentTarget.open)}
              {...stylex.props(rail.narrow)}
            >
              <summary {...stylex.props(rail.summary)}>
                <span {...stylex.props(rail.summaryLabel)}>On this page</span>
                <span {...stylex.props(rail.summaryCurrent)}>
                  {currentTitle ?? `${doc.sections.length} sections`}
                </span>
                <Icon
                  icon={ChevronDownIcon}
                  size={10}
                  strokeWidth={3}
                  aria-hidden="true"
                  {...stylex.props(rail.chevron, contentsOpen && rail.chevronOpen)}
                />
              </summary>
              <div {...stylex.props(rail.narrowList)}>
                <Contents
                  sections={doc.sections}
                  current={current}
                  onPick={() => setContentsOpen(false)}
                />
              </div>
            </details>
          </aside>

          <article aria-label={doc.title} {...stylex.props(read.article)}>
            {summary && (
              <section
                id={summary.id}
                aria-labelledby={`${summary.id}-title`}
                {...stylex.props(read.keyBox)}
              >
                <h2 id={`${summary.id}-title`} {...stylex.props(read.keyTitle)}>
                  {summary.title}
                </h2>
                {summary.blocks.map((block) => (
                  <BlockView key={blockKey(block)} block={block} />
                ))}
              </section>
            )}
            {numbered.map((section) => (
              <section
                key={section.id}
                id={section.id}
                aria-labelledby={`${section.id}-title`}
                {...stylex.props(read.section)}
              >
                <h2 id={`${section.id}-title`} {...stylex.props(read.heading)}>
                  <a href={`#${section.id}`} {...stylex.props(stylex.defaultMarker(), read.anchor)}>
                    {section.number && (
                      <span {...stylex.props(read.headingNumber)}>{section.number}</span>
                    )}
                    <span>{section.title}</span>
                    <Icon
                      icon={LinkIcon}
                      size={16}
                      strokeWidth={2.2}
                      aria-hidden="true"
                      {...stylex.props(read.linkIcon)}
                    />
                  </a>
                </h2>
                {section.blocks.map((block) => (
                  <BlockView key={blockKey(block)} block={block} />
                ))}
                {extras?.[section.number]}
              </section>
            ))}
          </article>
        </div>
        {after && <div {...stylex.props(read.after)}>{after}</div>}
      </div>
    </main>
  );
}

const stack = "@media (max-width: 960px)";
const ring = `2px solid ${c.copper}`;

const rail = stylex.create({
  aside: {
    position: { default: "sticky", [stack]: "static" },
    top: "100px",
    alignSelf: "start",
    maxHeight: { default: "calc(100svh - 124px)", [stack]: "none" },
    overflowY: { default: "auto", [stack]: "visible" },
    overscrollBehavior: "contain",
    scrollbarWidth: "thin",
    paddingRight: { default: "6px", [stack]: 0 },
    paddingBottom: { default: "24px", [stack]: "28px" },
    borderBottomWidth: { default: 0, [stack]: "1px" },
    borderBottomStyle: "solid",
    borderBottomColor: c.ink12,
  },
  kicker: {
    marginTop: 0,
    marginBottom: "12px",
    marginInline: 0,
    fontFamily: site.mono,
    fontSize: "11.5px",
    letterSpacing: "0.14em",
    textTransform: "uppercase",
    color: c.ink64,
  },
  gap: { marginTop: "36px" },
  // A hairline down the left of each list; the current entry draws it in copper.
  list: {
    display: "grid",
    marginBlock: 0,
    marginInline: 0,
    paddingBlock: 0,
    paddingInline: 0,
    listStyleType: "none",
    borderLeftWidth: "1px",
    borderLeftStyle: "solid",
    borderLeftColor: c.ink12,
  },
  documents: {
    display: { default: "grid", [stack]: "flex" },
    flexWrap: "wrap",
    rowGap: { default: 0, [stack]: "6px" },
    columnGap: { default: 0, [stack]: "6px" },
    borderLeftWidth: { default: "1px", [stack]: 0 },
  },
  link: {
    display: "flex",
    marginLeft: "-1px",
    paddingBlock: "6px",
    paddingLeft: "14px",
    paddingRight: "4px",
    borderLeftWidth: "2px",
    borderLeftStyle: "solid",
    borderLeftColor: { default: "transparent", ":hover": c.ink22 },
    color: { default: c.ink64, ":hover": c.ink },
    textDecoration: "none",
    lineHeight: 1.35,
    transitionProperty: "color, border-color, background-color",
    transitionDuration: { default: ".2s", [media.reduced]: "0s" },
    outline: { default: "none", ":focus-visible": ring },
    // Drawn inside the link, so the rail's scroll box never clips the ring.
    outlineOffset: "-2px",
  },
  document: {
    fontSize: "14.5px",
    fontWeight: 550,
    // On a phone the documents become a row of soft pills.
    marginLeft: { default: "-1px", [stack]: 0 },
    paddingBlock: { default: "6px", [stack]: "8px" },
    paddingRight: { default: "4px", [stack]: "14px" },
    borderLeftWidth: { default: "2px", [stack]: 0 },
    borderRadius: { default: 0, [stack]: "99px" },
    boxShadow: { default: "none", [stack]: `inset 0 0 0 1px ${c.ink12}` },
    backgroundColor: {
      default: "transparent",
      [stack]: { default: "transparent", ":hover": c.paperDeep },
    },
  },
  section: { columnGap: "10px", fontSize: "13.5px" },
  active: {
    color: c.ink,
    fontWeight: 650,
    borderLeftColor: { default: c.copper, ":hover": c.copper },
    backgroundColor: { default: "transparent", [stack]: c.paperDeep },
  },
  number: {
    flex: "none",
    width: "20px",
    fontFamily: site.mono,
    fontSize: "11.5px",
    fontWeight: 400,
    lineHeight: "18px",
    color: c.ink60,
    fontVariantNumeric: "tabular-nums",
  },
  security: {
    display: "inline-flex",
    alignItems: "center",
    columnGap: "8px",
    marginTop: "18px",
    paddingLeft: { default: "16px", [stack]: 0 },
    fontSize: "13.5px",
    fontWeight: 600,
    color: { default: c.ink, ":hover": c.cobalt },
    textDecorationLine: "underline",
    textDecorationThickness: "1px",
    textUnderlineOffset: "4px",
    textDecorationColor: { default: c.ink22, ":hover": "currentColor" },
    transitionProperty: "color, text-decoration-color",
    transitionDuration: { default: ".2s", [media.reduced]: "0s" },
    borderRadius: "4px",
    outline: { default: "none", ":focus-visible": ring },
    outlineOffset: "3px",
  },
  wide: { display: { default: "block", [stack]: "none" } },
  narrow: { display: { default: "none", [stack]: "block" }, marginTop: "22px" },
  // One full-width row, tall enough for a thumb, naming the section in view.
  summary: {
    display: "flex",
    alignItems: "center",
    columnGap: "12px",
    minHeight: "44px",
    boxSizing: "border-box",
    paddingBlock: "8px",
    paddingInline: "16px",
    borderRadius: "14px",
    backgroundColor: c.cream,
    boxShadow: `inset 0 0 0 1px ${c.ink12}`,
    cursor: "pointer",
    listStyleType: "none",
    userSelect: "none",
    "::-webkit-details-marker": { display: "none" },
    outline: { default: "none", ":focus-visible": ring },
    outlineOffset: "2px",
  },
  summaryLabel: {
    flex: "none",
    fontFamily: site.mono,
    fontSize: "11.5px",
    letterSpacing: "0.14em",
    textTransform: "uppercase",
    color: c.ink64,
  },
  summaryCurrent: {
    flex: "1",
    minWidth: 0,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    fontSize: "14px",
    fontWeight: 600,
    color: c.ink,
  },
  chevron: {
    flex: "none",
    color: c.ink64,
    transitionProperty: "transform",
    transitionDuration: { default: ".2s", [media.reduced]: "0s" },
  },
  chevronOpen: { transform: "rotate(180deg)" },
  narrowList: { marginTop: "14px", paddingLeft: "4px" },
});

const read = stylex.create({
  meta: {
    marginTop: "22px",
    marginBottom: 0,
    fontFamily: site.mono,
    fontSize: "12.5px",
    letterSpacing: "0.04em",
    color: c.cream72,
  },
  ground: { backgroundColor: c.paper, color: c.ink },
  layout: {
    display: "grid",
    gridTemplateColumns: { default: "220px minmax(0, 820px)", [stack]: "minmax(0, 1fr)" },
    justifyContent: "center",
    columnGap: "clamp(40px, 6vw, 96px)",
    rowGap: { default: "40px", [stack]: "32px" },
    paddingTop: { default: "72px", [stack]: "40px" },
    paddingBottom: { default: "128px", [stack]: "88px" },
  },
  article: {
    minWidth: 0,
    fontSize: "16.5px",
    lineHeight: 1.72,
    color: c.ink76,
    // Long legal words break cleanly in a narrow column instead of leaving ragged gaps.
    hyphens: { default: "manual", [media.phone]: "auto" },
  },
  keyBox: {
    marginBottom: "64px",
    paddingBlock: "24px",
    paddingInline: { default: "28px", [media.phone]: "20px" },
    borderRadius: "18px",
    backgroundColor: c.cream,
    boxShadow: `0 0 0 1px ${c.ink12}`,
    scrollMarginTop: "100px",
  },
  keyTitle: {
    marginTop: 0,
    marginBottom: "14px",
    marginInline: 0,
    fontFamily: site.mono,
    fontSize: "11.5px",
    fontWeight: 400,
    letterSpacing: "0.14em",
    textTransform: "uppercase",
    color: c.copper,
  },
  section: {
    paddingTop: "44px",
    marginTop: "44px",
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: c.ink12,
    scrollMarginTop: "60px",
  },
  heading: {
    marginTop: 0,
    marginBottom: "22px",
    marginInline: 0,
    fontSize: "clamp(22px, 2.1vw, 28px)",
    fontWeight: 800,
    lineHeight: 1.18,
    letterSpacing: "-0.03em",
    color: c.ink,
    textWrap: "balance",
  },
  anchor: {
    display: "inline-flex",
    alignItems: "baseline",
    columnGap: "0.4em",
    color: "inherit",
    textDecoration: "none",
    outline: { default: "none", ":focus-visible": ring },
    outlineOffset: "4px",
    borderRadius: "4px",
  },
  headingNumber: {
    flex: "none",
    fontFamily: site.serif,
    fontStyle: "italic",
    fontWeight: 500,
    letterSpacing: "-0.02em",
    color: c.copper,
  },
  linkIcon: {
    flex: "none",
    alignSelf: "center",
    color: c.ink22,
    opacity: {
      default: 0,
      [stylex.when.ancestor(":hover")]: 1,
      [stylex.when.ancestor(":focus-visible")]: 1,
    },
    transition: { default: "opacity .2s", [media.reduced]: "none" },
  },
  subheading: {
    marginTop: "34px",
    marginBottom: "14px",
    marginInline: 0,
    fontSize: "18px",
    fontWeight: 750,
    letterSpacing: "-0.02em",
    lineHeight: 1.3,
    color: c.ink,
    textWrap: "balance",
    scrollMarginTop: "100px",
  },
  // The last block of a section drops its margin, so every section closes on the same space.
  paragraph: {
    marginTop: 0,
    marginBottom: { default: "16px", ":last-child": 0 },
    marginInline: 0,
    textWrap: "pretty",
  },
  // A numbered clause hangs its number in a narrow margin, so the text keeps one left edge.
  clause: {
    display: "grid",
    gridTemplateColumns: { default: "3.6em minmax(0, 1fr)", [media.phone]: "minmax(0, 1fr)" },
    columnGap: "0.5em",
    scrollMarginTop: "100px",
  },
  clauseNumber: {
    justifySelf: "start",
    paddingTop: "0.22em",
    fontFamily: site.mono,
    fontSize: "12.5px",
    lineHeight: "inherit",
    letterSpacing: "0.02em",
    color: { default: c.ink60, ":hover": c.copper },
    textDecoration: "none",
    fontVariantNumeric: "tabular-nums",
    transitionProperty: "color",
    transitionDuration: { default: ".2s", [media.reduced]: "0s" },
    borderRadius: "3px",
    outline: { default: "none", ":focus-visible": ring },
    outlineOffset: "2px",
  },
  letters: {
    display: "grid",
    rowGap: "8px",
    marginTop: "-4px",
    marginBottom: { default: "18px", ":last-child": 0 },
    marginInline: 0,
    paddingBlock: 0,
    paddingRight: 0,
    paddingLeft: { default: "4.1em", [media.phone]: "0.4em" },
    listStyleType: "none",
  },
  letter: { display: "grid", gridTemplateColumns: "2.6em minmax(0, 1fr)", textWrap: "pretty" },
  mark: {
    fontFamily: site.mono,
    fontSize: "12.5px",
    lineHeight: "inherit",
    paddingTop: "0.18em",
    color: c.ink60,
  },
  bullets: {
    display: "grid",
    rowGap: "10px",
    marginTop: 0,
    marginBottom: { default: "18px", ":last-child": 0 },
    marginInline: 0,
    paddingBlock: 0,
    paddingInline: 0,
    listStyleType: "none",
  },
  bullet: { display: "grid", gridTemplateColumns: "22px minmax(0, 1fr)", textWrap: "pretty" },
  dash: {
    display: "block",
    width: "9px",
    height: "1.5px",
    marginTop: "0.86em",
    borderRadius: "2px",
    backgroundColor: c.copper,
  },
  numbers: {
    display: "grid",
    rowGap: "8px",
    marginTop: 0,
    marginBottom: { default: "18px", ":last-child": 0 },
    marginInline: 0,
    paddingLeft: "1.4em",
  },
  numbered: { paddingLeft: "0.3em", textWrap: "pretty" },
  tableWrap: {
    overflowX: { default: "visible", "@media (max-width: 640px)": "auto" },
    marginTop: "10px",
    marginBottom: { default: "28px", ":last-child": 0 },
    marginInline: 0,
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: c.ink22,
  },
  table: {
    width: "100%",
    tableLayout: "auto",
    borderCollapse: "collapse",
    fontSize: "13.5px",
    lineHeight: 1.5,
    fontVariantNumeric: "tabular-nums",
    // Cells keep whole words; the wrapper scrolls on a phone instead.
    hyphens: "manual",
  },
  th: {
    paddingTop: "12px",
    paddingBottom: "10px",
    paddingRight: "14px",
    paddingLeft: 0,
    textAlign: "left",
    verticalAlign: "bottom",
    fontFamily: site.mono,
    fontSize: "11px",
    fontWeight: 400,
    letterSpacing: "0.1em",
    textTransform: "uppercase",
    color: c.ink64,
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.ink22,
  },
  td: {
    paddingTop: "13px",
    paddingBottom: "13px",
    paddingRight: "18px",
    paddingLeft: 0,
    verticalAlign: "top",
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.ink12,
  },
  firstCell: { color: c.ink, fontWeight: 600 },
  quote: {
    marginTop: "8px",
    marginBottom: { default: "24px", ":last-child": 0 },
    marginInline: 0,
    paddingBlock: "4px",
    paddingLeft: "22px",
    paddingRight: 0,
    borderLeftWidth: "2px",
    borderLeftStyle: "solid",
    borderLeftColor: c.ink22,
    fontSize: "15px",
    lineHeight: 1.7,
  },
  quoteParagraph: {
    marginTop: 0,
    marginBottom: { default: "14px", ":last-child": 0 },
    marginInline: 0,
    textWrap: "pretty",
  },
  strong: { color: c.ink, fontWeight: 650 },
  code: {
    paddingInline: "0.36em",
    paddingBlock: "0.1em",
    borderRadius: "5px",
    backgroundColor: c.paperDeep,
    color: c.ink,
    fontFamily: site.mono,
    fontSize: "0.84em",
    overflowWrap: "anywhere",
    hyphens: "manual",
  },
  link: {
    color: { default: c.ink, ":hover": c.cobalt },
    textDecorationLine: "underline",
    textDecorationThickness: "1px",
    textUnderlineOffset: "3px",
    textDecorationColor: { default: c.ink22, ":hover": "currentColor" },
    transitionProperty: "color, text-decoration-color",
    transitionDuration: { default: ".2s", [media.reduced]: "0s" },
    borderRadius: "2px",
    outline: { default: "none", ":focus-visible": ring },
    outlineOffset: "2px",
  },
  after: {
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: c.ink12,
    width: "min(1200px, 100% - 48px)",
    marginInline: "auto",
  },
});
