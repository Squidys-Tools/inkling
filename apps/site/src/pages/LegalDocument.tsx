import * as stylex from "@stylexjs/stylex";
import { Icon, LinkIcon, ShieldCheckIcon } from "inkling-ui/icons";
import { type ReactNode, useEffect, useRef, useState } from "react";
import acceptableUse from "../legal/acceptable-use.md?raw";
import cookies from "../legal/cookies.md?raw";
import copyright from "../legal/copyright.md?raw";
import openSource from "../legal/open-source.md?raw";
import privacy from "../legal/privacy.md?raw";
import refunds from "../legal/refunds.md?raw";
import subprocessors from "../legal/subprocessors.md?raw";
import terms from "../legal/terms.md?raw";
import trademarks from "../legal/trademarks.md?raw";
import { paintColor as c } from "../tokens.stylex.ts";
import { media, site } from "../landing/site.stylex.ts";
import { column } from "../landing/type.ts";
import { pose } from "./LiveBlot.tsx";
import { PageTop, pageStyles } from "./PageTop.tsx";
import { useTextReveal } from "./motion.ts";

// ---------------------------------------------------------------------------------------------
// The documents
// ---------------------------------------------------------------------------------------------

export type LegalSlug =
  | "privacy"
  | "terms"
  | "acceptable-use"
  | "copyright"
  | "refunds"
  | "cookies"
  | "subprocessors"
  | "open-source"
  | "trademarks";

export const legalDocuments: {
  slug: LegalSlug;
  path: `/legal/${LegalSlug}`;
  label: string;
  title: string;
  accent: string;
  summary: string;
  source: string;
}[] = [
  {
    slug: "privacy",
    path: "/legal/privacy",
    label: "Privacy Policy",
    title: "Privacy",
    accent: "policy.",
    summary:
      "What we collect through Inkling Cloud and this site, what we never collect from the app, and your rights.",
    source: privacy,
  },
  {
    slug: "terms",
    path: "/legal/terms",
    label: "Terms of Service",
    title: "Terms of",
    accent: "service.",
    summary:
      "The agreement for Inkling Cloud: the beta, encryption and your keys, shared links, fees and leaving.",
    source: terms,
  },
  {
    slug: "acceptable-use",
    path: "/legal/acceptable-use",
    label: "Acceptable Use",
    title: "Acceptable",
    accent: "use.",
    summary:
      "What is not allowed on Inkling Cloud or shared Pile and Trail links, and how abuse reports are handled.",
    source: acceptableUse,
  },
  {
    slug: "copyright",
    path: "/legal/copyright",
    label: "Copyright & Takedown",
    title: "Copyright &",
    accent: "takedowns.",
    summary:
      "How to submit DMCA or copyright takedown notices, counter-notices, and repeat-infringer rules.",
    source: copyright,
  },
  {
    slug: "refunds",
    path: "/legal/refunds",
    label: "Billing & Refunds",
    title: "Billing &",
    accent: "refunds.",
    summary:
      "Invite-only beta terms, Beta Founder lock-in rules, cancellations, and 14-day initial refunds.",
    source: refunds,
  },
  {
    slug: "cookies",
    path: "/legal/cookies",
    label: "Cookie Notice",
    title: "Cookies",
    accent: "& storage.",
    summary:
      "The cookies and browser storage each inkling property uses, and the ones we never use.",
    source: cookies,
  },
  {
    slug: "subprocessors",
    path: "/legal/subprocessors",
    label: "Subprocessors",
    // A soft hyphen, so the long word can break on a phone.
    title: "Sub­processors",
    accent: "notice.",
    summary:
      "Who helps run inkling, what each of them receives, and where your library is stored.",
    source: subprocessors,
  },
  {
    slug: "open-source",
    path: "/legal/open-source",
    label: "Open Source & Credits",
    title: "Open source",
    accent: "& credits.",
    summary:
      "The MIT License, what it covers, third-party components, trademarks, and the people behind our pictures.",
    source: openSource,
  },
  {
    slug: "trademarks",
    path: "/legal/trademarks",
    label: "Brand & Forks",
    title: "Brand &",
    accent: "forks.",
    summary:
      "What you can do freely with MIT forks, and how to name and icon modified builds cleanly.",
    source: trademarks,
  },
];

export function legalDocument(slug: LegalSlug) {
  return legalDocuments.find((entry) => entry.slug === slug)!;
}

// ---------------------------------------------------------------------------------------------
// Parsing: just the Markdown these five files use, read once per file.
// ---------------------------------------------------------------------------------------------

type Block =
  | { kind: "paragraph"; text: string; clause?: string }
  | { kind: "letters"; items: { mark: string; text: string }[] }
  | { kind: "bullets"; items: string[] }
  | { kind: "numbers"; items: string[] }
  | { kind: "table"; head: string[]; rows: string[][] }
  | { kind: "quote"; paragraphs: string[] }
  | { kind: "subheading"; text: string; id: string };

type Section = { id: string; number: string; title: string; blocks: Block[] };

export type ParsedDocument = {
  title: string;
  meta: { label: string; value: string }[];
  sections: Section[];
};

const slugify = (text: string) =>
  text
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");

const cells = (line: string) =>
  line
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((cell) => cell.trim());

const clauseStart = /^(\d+(?:\.\d+)+\.)\s+/;
const letterStart = /^\(([a-z]{1,4})\)\s+/;
const numberStart = /^\d+\.\s+/;

const parsed = new Map<string, ParsedDocument>();

export function parseLegal(source: string): ParsedDocument {
  const known = parsed.get(source);
  if (known) return known;

  const doc: ParsedDocument = { title: "", meta: [], sections: [] };
  const lines = source.replace(/<!--[\s\S]*?-->/g, "").split(/\r?\n/);
  let section: Section | null = null;
  let paragraph: string[] = [];

  const push = (block: Block) => {
    section?.blocks.push(block);
  };
  const flush = () => {
    if (!paragraph.length) return;
    const text = paragraph.join(" ");
    paragraph = [];
    const clause = clauseStart.exec(text);
    if (clause) push({ kind: "paragraph", clause: clause[1], text: text.slice(clause[0].length) });
    else push({ kind: "paragraph", text });
  };

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]!.trimEnd();
    const bare = line.trim();

    if (!bare) {
      flush();
      continue;
    }
    if (bare.startsWith("# ")) {
      flush();
      doc.title = bare.slice(2).trim();
      continue;
    }
    if (bare.startsWith("## ")) {
      flush();
      const heading = bare.slice(3).trim();
      const numbered = /^(\d+)\.\s+(.+)$/.exec(heading);
      section = {
        id: slugify(heading),
        number: numbered ? numbered[1]! : "",
        title: numbered ? numbered[2]! : heading,
        blocks: [],
      };
      doc.sections.push(section);
      continue;
    }
    // Before the first section, the bold label lines are the document's dates.
    if (!section) {
      const meta = /^\*\*(.+?):\*\*\s*(.*)$/.exec(bare);
      if (meta) doc.meta.push({ label: meta[1]!, value: meta[2]! });
      continue;
    }
    if (bare.startsWith("### ")) {
      flush();
      const text = bare.slice(4).trim();
      push({ kind: "subheading", text, id: `${section.id}-${slugify(text)}` });
      continue;
    }
    if (bare.startsWith("|")) {
      flush();
      const rows: string[][] = [];
      for (; i < lines.length && lines[i]!.trim().startsWith("|"); i++) {
        const row = lines[i]!.trim();
        if (/^\|?\s*:?-{3,}/.test(row)) continue;
        rows.push(cells(row));
      }
      i--;
      const [head = [], ...body] = rows;
      push({ kind: "table", head, rows: body });
      continue;
    }
    if (bare.startsWith(">")) {
      flush();
      const paragraphs: string[] = [];
      let current: string[] = [];
      for (; i < lines.length && lines[i]!.trim().startsWith(">"); i++) {
        const text = lines[i]!.trim().replace(/^>\s?/, "");
        if (text) current.push(text);
        else if (current.length) {
          paragraphs.push(current.join(" "));
          current = [];
        }
      }
      if (current.length) paragraphs.push(current.join(" "));
      i--;
      push({ kind: "quote", paragraphs });
      continue;
    }
    if (bare.startsWith("- ")) {
      flush();
      const items: string[] = [];
      for (; i < lines.length && lines[i]!.trim().startsWith("- "); i++) {
        items.push(lines[i]!.trim().slice(2));
      }
      i--;
      push({ kind: "bullets", items });
      continue;
    }
    if (letterStart.test(bare)) {
      flush();
      const items: { mark: string; text: string }[] = [];
      for (; i < lines.length; i++) {
        const match = letterStart.exec(lines[i]!.trim());
        if (!match) break;
        items.push({ mark: `(${match[1]})`, text: lines[i]!.trim().slice(match[0].length) });
      }
      i--;
      push({ kind: "letters", items });
      continue;
    }
    if (numberStart.test(bare) && !clauseStart.test(bare) && !paragraph.length) {
      const items: string[] = [];
      for (; i < lines.length; i++) {
        const row = lines[i]!.trim();
        if (!numberStart.test(row) || clauseStart.test(row)) break;
        items.push(row.replace(numberStart, ""));
      }
      i--;
      push({ kind: "numbers", items });
      continue;
    }
    paragraph.push(bare);
  }
  flush();
  parsed.set(source, doc);
  return doc;
}

// ---------------------------------------------------------------------------------------------
// Inline Markdown: code, bold, italic and links.
// ---------------------------------------------------------------------------------------------

const inlineToken = /(`[^`]+`)|(\*\*.+?\*\*)|(\*[^*\s][^*]*\*)|(\[[^\]]+\]\([^)\s]+\))/g;

// A link between the documents points at its page here; anything else leaves the site.
function resolve(href: string) {
  const local = /^([a-z-]+)\.md(#.*)?$/.exec(href);
  if (local) return { href: `/legal/${local[1]}${local[2] ?? ""}`, external: false };
  return { href, external: /^https?:/.test(href) };
}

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
      const split = /^\[([^\]]+)\]\(([^)\s]+)\)$/.exec(link)!;
      const target = resolve(split[2]!);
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

const clauseId = (clause: string) => `clause-${clause.replace(/\.$/, "").replaceAll(".", "-")}`;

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
                {block.head.map((cell, i) => (
                  <th key={i} scope="col" {...stylex.props(read.th)}>
                    <Inline text={cell.replace(/\*\*/g, "")} />
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {block.rows.map((row, r) => (
                <tr key={r}>
                  {block.head.map((_, i) => (
                    <td key={i} {...stylex.props(read.td, i === 0 && read.firstCell)}>
                      <Inline text={row[i] ?? ""} />
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      );
    case "quote":
      return (
        <blockquote {...stylex.props(read.quote)}>
          {block.paragraphs.map((text, i) => (
            <p key={i} {...stylex.props(read.quoteParagraph)}>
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

/** Which section's heading has passed the top of the screen, for the rail's marker. */
function useCurrentSection(ids: string[]) {
  const [current, setCurrent] = useState<string | null>(null);
  useEffect(() => {
    let frame = 0;
    const measure = () => {
      frame = 0;
      let found: string | null = null;
      for (const id of ids) {
        const element = document.getElementById(id);
        if (element && element.getBoundingClientRect().top <= 160) found = id;
      }
      setCurrent(found);
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(measure);
    };
    measure();
    window.addEventListener("scroll", schedule, { passive: true });
    window.addEventListener("resize", schedule);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("scroll", schedule);
      window.removeEventListener("resize", schedule);
    };
  }, [ids]);
  return current;
}

function Contents({ sections, current }: { sections: Section[]; current: string | null }) {
  return (
    <ol {...stylex.props(rail.list)}>
      {sections.map((section) => (
        <li key={section.id}>
          <a
            href={`#${section.id}`}
            aria-current={current === section.id ? "location" : undefined}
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
  const summary = doc.sections.find((section) => !section.number);
  const numbered = doc.sections.filter((section) => section !== summary);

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
          <aside aria-label="Legal documents" {...stylex.props(rail.aside)}>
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

            <div {...stylex.props(rail.wide)}>
              <p {...stylex.props(rail.kicker, rail.gap)}>On this page</p>
              <Contents sections={doc.sections} current={current} />
            </div>
            <details {...stylex.props(rail.narrow)}>
              <summary {...stylex.props(rail.summary)}>
                On this page · {doc.sections.length} sections
              </summary>
              <Contents sections={doc.sections} current={current} />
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
                {summary.blocks.map((block, i) => (
                  <BlockView key={i} block={block} />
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
                  <a
                    href={`#${section.id}`}
                    {...stylex.props(stylex.defaultMarker(), read.anchor)}
                  >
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
                {section.blocks.map((block, i) => (
                  <BlockView key={i} block={block} />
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
    padding: 0,
    listStyleType: "none",
    borderLeftWidth: "1px",
    borderLeftStyle: "solid",
    borderLeftColor: c.ink12,
  },
  documents: {
    display: { default: "grid", [stack]: "flex" },
    flexWrap: "wrap",
    gap: { default: 0, [stack]: "6px" },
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
    transitionProperty: "color, border-color",
    transitionDuration: ".2s",
    outline: { default: "none", ":focus-visible": `2px solid ${c.copper}` },
    outlineOffset: "2px",
  },
  document: {
    fontSize: "14.5px",
    fontWeight: 550,
    // On a phone the documents become a row of soft pills.
    marginLeft: { default: "-1px", [stack]: 0 },
    paddingLeft: { default: "14px", [stack]: "12px" },
    paddingRight: { default: "4px", [stack]: "12px" },
    borderLeftWidth: { default: "2px", [stack]: 0 },
    borderRadius: { default: 0, [stack]: "99px" },
    boxShadow: { default: "none", [stack]: `inset 0 0 0 1px ${c.ink12}` },
  },
  section: { gap: "10px", fontSize: "13.5px" },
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
    gap: "8px",
    marginTop: "18px",
    paddingLeft: { default: "16px", [stack]: 0 },
    fontSize: "13.5px",
    fontWeight: 600,
    color: { default: c.ink, ":hover": c.cobalt },
    textDecorationLine: "underline",
    textDecorationThickness: "1px",
    textUnderlineOffset: "4px",
    textDecorationColor: { default: c.ink22, ":hover": "currentColor" },
    outline: { default: "none", ":focus-visible": `2px solid ${c.copper}` },
    outlineOffset: "3px",
  },
  wide: { display: { default: "block", [stack]: "none" } },
  narrow: { display: { default: "none", [stack]: "block" }, marginTop: "22px" },
  summary: {
    cursor: "pointer",
    marginBottom: "12px",
    fontFamily: site.mono,
    fontSize: "11.5px",
    letterSpacing: "0.14em",
    textTransform: "uppercase",
    color: c.ink64,
  },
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
    rowGap: "40px",
    paddingTop: { default: "72px", [stack]: "40px" },
    paddingBottom: { default: "128px", [stack]: "88px" },
  },
  article: { minWidth: 0, fontSize: "16.5px", lineHeight: 1.72, color: c.ink76 },
  keyBox: {
    marginBottom: "64px",
    paddingBlock: "24px",
    paddingInline: "28px",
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
    gap: "0.4em",
    color: "inherit",
    textDecoration: "none",
    outline: { default: "none", ":focus-visible": `2px solid ${c.copper}` },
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
    scrollMarginTop: "100px",
  },
  paragraph: { marginTop: 0, marginBottom: "16px", marginInline: 0, textWrap: "pretty" },
  // A numbered clause hangs its number in a narrow margin, so the text keeps one left edge.
  clause: {
    display: "grid",
    gridTemplateColumns: { default: "3.6em minmax(0, 1fr)", [media.phone]: "minmax(0, 1fr)" },
    columnGap: "0.5em",
    scrollMarginTop: "100px",
  },
  clauseNumber: {
    paddingTop: "0.22em",
    fontFamily: site.mono,
    fontSize: "12.5px",
    lineHeight: "inherit",
    letterSpacing: "0.02em",
    color: { default: c.ink60, ":hover": c.copper },
    textDecoration: "none",
    fontVariantNumeric: "tabular-nums",
    outline: { default: "none", ":focus-visible": `2px solid ${c.copper}` },
    outlineOffset: "2px",
  },
  letters: {
    display: "grid",
    rowGap: "8px",
    marginTop: "-4px",
    marginBottom: "18px",
    marginInline: 0,
    paddingRight: 0,
    paddingLeft: { default: "4.1em", [media.phone]: "0.4em" },
    listStyleType: "none",
  },
  letter: { display: "grid", gridTemplateColumns: "2.6em minmax(0, 1fr)" },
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
    marginBottom: "18px",
    marginInline: 0,
    padding: 0,
    listStyleType: "none",
  },
  bullet: { display: "grid", gridTemplateColumns: "22px minmax(0, 1fr)" },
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
    marginBottom: "18px",
    marginInline: 0,
    paddingLeft: "1.4em",
  },
  numbered: { paddingLeft: "0.3em" },
  tableWrap: {
    overflowX: { default: "visible", "@media (max-width: 640px)": "auto" },
    marginTop: "10px",
    marginBottom: "28px",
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
    marginBottom: "24px",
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
  quoteParagraph: { marginTop: 0, marginBottom: "14px", marginInline: 0 },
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
  },
  link: {
    color: { default: c.ink, ":hover": c.cobalt },
    textDecorationLine: "underline",
    textDecorationThickness: "1px",
    textUnderlineOffset: "3px",
    textDecorationColor: { default: c.ink22, ":hover": "currentColor" },
    transitionProperty: "color, text-decoration-color",
    transitionDuration: ".2s",
    outline: { default: "none", ":focus-visible": `2px solid ${c.copper}` },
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
