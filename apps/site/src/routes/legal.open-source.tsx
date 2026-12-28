import * as stylex from "@stylexjs/stylex";
import { createFileRoute } from "@tanstack/react-router";
import { useMemo, useState } from "react";
import bom from "virtual:inkling-bom";
import { seedItems } from "../../../renderer/src/library/preview/site/seed-data.ts";
import { paintColor as c } from "../tokens.stylex.ts";
import { site } from "../landing/site.stylex.ts";
import { seo } from "../layout/seo.ts";
import { cover, picture } from "../media.ts";
import { imageCredits } from "../pages/imageCredits.ts";
import { LegalDocument } from "../pages/LegalDocument.tsx";
import { legalDocument } from "../pages/legalDocuments.ts";

const entry = legalDocument("open-source");

export const Route = createFileRoute("/legal/open-source")({
  head: () =>
    seo({ title: `${entry.label} · inkling`, description: entry.summary, path: entry.path }),
  component: OpenSource,
});

const unsplashLicense = "https://unsplash.com/license";

const files = import.meta.glob<string>("../../../renderer/src/library/preview/site/*.jpg", {
  eager: true,
  query: "?url",
  import: "default",
});

// The demo library's photos, which the landing page also shows, with the credit each carries.
const photos = seedItems.flatMap(({ title, description, file, credit }) =>
  file && credit
    ? [
        {
          title,
          alt: description ?? "",
          src: files[`../../../renderer/src/library/preview/site/${file}`],
          author: credit.author,
          source: credit.url,
        },
      ]
    : [],
);

const s = stylex.create({
  credits: { display: "flex", flexDirection: "column", gap: "40px", marginTop: "12px" },
  group: { display: "flex", flexDirection: "column", gap: "18px" },
  title: {
    margin: 0,
    fontFamily: site.mono,
    fontSize: "11.5px",
    fontWeight: 400,
    letterSpacing: "0.14em",
    textTransform: "uppercase",
    color: c.ink64,
  },
  intro: { margin: 0, fontSize: "15.5px", lineHeight: 1.6, color: c.ink76 },
  grid: {
    display: "grid",
    gridTemplateColumns: "repeat(auto-fill, minmax(150px, 1fr))",
    columnGap: "20px",
    rowGap: "28px",
    marginBlock: 0,
    marginInline: 0,
    padding: 0,
    listStyleType: "none",
  },
  figure: { display: "flex", flexDirection: "column", gap: "10px", minWidth: 0 },
  image: {
    display: "block",
    width: "100%",
    height: "auto",
    aspectRatio: "3 / 4",
    objectFit: "cover",
    borderRadius: "10px",
    backgroundColor: c.paperDeep,
    boxShadow: `0 0 0 1px ${c.ink07}`,
  },
  name: {
    margin: 0,
    fontSize: "14.5px",
    fontWeight: 650,
    lineHeight: 1.35,
    letterSpacing: "-0.01em",
    color: c.ink,
  },
  by: { margin: 0, fontSize: "13px", lineHeight: 1.45, color: c.ink64 },
  license: {
    display: "block",
    marginTop: "2px",
    fontFamily: site.mono,
    fontSize: "11px",
    letterSpacing: "0.04em",
  },
  link: {
    color: { default: c.ink, ":hover": c.cobalt },
    textDecorationLine: "underline",
    textDecorationThickness: "1px",
    textUnderlineOffset: "3px",
    textDecorationColor: { default: c.ink22, ":hover": "currentColor" },
    outline: { default: "none", ":focus-visible": `2px solid ${c.copper}` },
    outlineOffset: "2px",
  },
  bomWrap: {
    display: "flex",
    flexDirection: "column",
    gap: "16px",
    marginTop: "20px",
    paddingBlock: "20px",
    paddingInline: "22px",
    borderRadius: "16px",
    backgroundColor: c.cream,
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.ink12,
  },
  bomTop: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    justifyContent: "space-between",
    rowGap: "12px",
    columnGap: "16px",
  },
  bomCount: {
    margin: 0,
    fontFamily: site.mono,
    fontSize: "12px",
    letterSpacing: "0.04em",
    color: c.ink64,
  },
  bomControls: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    gap: "8px",
  },
  bomTab: {
    appearance: "none",
    paddingBlock: "6px",
    paddingInline: "12px",
    borderRadius: "999px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.ink12,
    backgroundColor: "transparent",
    color: c.ink64,
    fontFamily: site.mono,
    fontSize: "11.5px",
    cursor: "pointer",
  },
  bomTabActive: {
    backgroundColor: c.ink,
    borderColor: c.ink,
    color: c.cream,
  },
  bomSearch: {
    width: "100%",
    boxSizing: "border-box",
    paddingBlock: "9px",
    paddingInline: "13px",
    borderRadius: "10px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.ink12,
    backgroundColor: c.paper,
    color: c.ink,
    fontFamily: site.sans,
    fontSize: "14px",
    outline: { default: "none", ":focus-visible": `2px solid ${c.copper}` },
    outlineOffset: "2px",
  },
  bomTable: {
    width: "100%",
    borderCollapse: "collapse",
    fontSize: "13px",
    lineHeight: 1.45,
  },
  bomTh: {
    paddingTop: "8px",
    paddingBottom: "8px",
    paddingRight: "12px",
    paddingLeft: 0,
    textAlign: "left",
    fontFamily: site.mono,
    fontSize: "11px",
    fontWeight: 400,
    letterSpacing: "0.1em",
    textTransform: "uppercase",
    color: c.ink60,
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.ink12,
  },
  bomTd: {
    paddingTop: "8px",
    paddingBottom: "8px",
    paddingRight: "12px",
    paddingLeft: 0,
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.ink07,
    color: c.ink76,
    overflowWrap: "break-word",
  },
  bomName: { color: c.ink, fontWeight: 600 },
  bomMono: { fontFamily: site.mono, fontSize: "12px" },
  bomMore: {
    appearance: "none",
    alignSelf: "flex-start",
    paddingBlock: "7px",
    paddingInline: "14px",
    borderRadius: "999px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.ink22,
    backgroundColor: "transparent",
    color: c.ink,
    fontFamily: site.sans,
    fontSize: "13px",
    fontWeight: 600,
    cursor: "pointer",
  },
  plain: { margin: 0, fontSize: "15.5px", lineHeight: 1.65, color: c.ink76 },
});

function Credits() {
  return (
    <div {...stylex.props(s.credits)}>
      <section aria-labelledby="credits-photographs" {...stylex.props(s.group)}>
        <h3 id="credits-photographs" {...stylex.props(s.title)}>
          Photographs
        </h3>
        <p {...stylex.props(s.intro)}>
          These appear on the landing page and in the demo library. They are from Unsplash, used
          under the{" "}
          <a href={unsplashLicense} target="_blank" rel="noreferrer" {...stylex.props(s.link)}>
            Unsplash License
          </a>
          . Thank you to the people who took them.
        </p>
        <ul {...stylex.props(s.grid)}>
          {photos.map((photo) => (
            <li key={photo.source} {...stylex.props(s.figure)}>
              <img
                src={photo.src}
                alt={photo.alt}
                width="720"
                height="960"
                loading="lazy"
                {...stylex.props(s.image)}
              />
              <p {...stylex.props(s.name)}>{photo.title}</p>
              <p {...stylex.props(s.by)}>
                Photo by{" "}
                <a href={photo.source} target="_blank" rel="noreferrer" {...stylex.props(s.link)}>
                  {photo.author}
                </a>
                <span {...stylex.props(s.license)}>Unsplash License</span>
              </p>
            </li>
          ))}
        </ul>
      </section>

      <section aria-labelledby="credits-art" {...stylex.props(s.group)}>
        <h3 id="credits-art" {...stylex.props(s.title)}>
          Art and space imagery
        </h3>
        <ul {...stylex.props(s.grid)}>
          {imageCredits.map(({ name, title, author, source, license }) => {
            const mediaPath = `things/${name}`;
            return (
              <li key={name} {...stylex.props(s.figure)}>
                <img
                  {...picture(mediaPath, cover(mediaPath, 200, 267))}
                  alt=""
                  loading="lazy"
                  {...stylex.props(s.image)}
                />
                <p {...stylex.props(s.name)}>
                  <a href={source} target="_blank" rel="noreferrer" {...stylex.props(s.link)}>
                    {title}
                  </a>
                </p>
                <p {...stylex.props(s.by)}>
                  {author}
                  <span {...stylex.props(s.license)}>{license}</span>
                </p>
              </li>
            );
          })}
        </ul>
      </section>

      <section aria-labelledby="credits-type" {...stylex.props(s.group)}>
        <h3 id="credits-type" {...stylex.props(s.title)}>
          Typography
        </h3>
        <p {...stylex.props(s.plain)}>
          Epilogue by the Epilogue Project Authors is distributed under the{" "}
          <a
            href="https://github.com/google/fonts/blob/main/ofl/epilogue/OFL.txt"
            target="_blank"
            rel="noreferrer"
            {...stylex.props(s.link)}
          >
            SIL Open Font License 1.1
          </a>
          .
        </p>
      </section>

      <section aria-labelledby="credits-app" {...stylex.props(s.group)}>
        <h3 id="credits-app" {...stylex.props(s.title)}>
          Pictures of the app
        </h3>
        <p {...stylex.props(s.plain)}>
          Pictures of the library and of notes are real inkling screens, filled with sample items
          made for them rather than anyone’s personal library.
        </p>
      </section>
    </div>
  );
}


const INITIAL_BOM_ROWS = 20;

function BomInventory() {
  const [filter, setFilter] = useState<"all" | "rust" | "javascript">("all");
  const [query, setQuery] = useState("");
  const [expanded, setExpanded] = useState(false);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return bom.components.filter((item) => {
      if (filter !== "all" && item.ecosystem !== filter) return false;
      if (!q) return true;
      return (
        item.name.toLowerCase().includes(q) ||
        item.license.toLowerCase().includes(q) ||
        item.version.toLowerCase().includes(q)
      );
    });
  }, [filter, query]);

  const visible = expanded || query.trim() !== "" ? filtered : filtered.slice(0, INITIAL_BOM_ROWS);

  return (
    <div {...stylex.props(s.bomWrap)}>
      <div {...stylex.props(s.bomTop)}>
        <p {...stylex.props(s.bomCount)}>
          {bom.summary.total} components ({bom.summary.rust} Rust · {bom.summary.javascript} JS)
        </p>
        <div role="tablist" aria-label="Filter ecosystem" {...stylex.props(s.bomControls)}>
          {(
            [
              ["all", "All"],
              ["rust", "Rust"],
              ["javascript", "JavaScript"],
            ] as const
          ).map(([key, label]) => (
            <button
              key={key}
              type="button"
              role="tab"
              aria-selected={filter === key}
              onClick={() => setFilter(key)}
              {...stylex.props(s.bomTab, filter === key && s.bomTabActive)}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      <input
        type="search"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder="Filter components by name, version, or SPDX license…"
        aria-label="Filter third-party components"
        {...stylex.props(s.bomSearch)}
      />

      <table {...stylex.props(s.bomTable)}>
        <thead>
          <tr>
            <th scope="col" {...stylex.props(s.bomTh)}>Component</th>
            <th scope="col" {...stylex.props(s.bomTh)}>Version</th>
            <th scope="col" {...stylex.props(s.bomTh)}>License</th>
            <th scope="col" {...stylex.props(s.bomTh)}>Ecosystem</th>
          </tr>
        </thead>
        <tbody>
          {visible.map((item) => (
            <tr key={`${item.ecosystem}-${item.name}-${item.version}`}>
              <td {...stylex.props(s.bomTd, s.bomName)}>
                {item.url ? (
                  <a href={item.url} target="_blank" rel="noreferrer" {...stylex.props(s.link)}>
                    {item.name}
                  </a>
                ) : (
                  item.name
                )}
              </td>
              <td {...stylex.props(s.bomTd, s.bomMono)}>{item.version}</td>
              <td {...stylex.props(s.bomTd, s.bomMono)}>{item.license}</td>
              <td {...stylex.props(s.bomTd, s.bomMono)}>{item.ecosystem}</td>
            </tr>
          ))}
        </tbody>
      </table>

      {!expanded && query.trim() === "" && filtered.length > INITIAL_BOM_ROWS && (
        <button
          type="button"
          onClick={() => setExpanded(true)}
          {...stylex.props(s.bomMore)}
        >
          Show all {filtered.length} components
        </button>
      )}
    </div>
  );
}

function OpenSource() {
  return <LegalDocument slug="open-source" extras={{ "5": <BomInventory />, "13": <Credits /> }} />;
}
