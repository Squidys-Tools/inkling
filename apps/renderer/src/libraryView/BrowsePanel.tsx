import type { SearchKind } from "@inkling/contracts/item-kinds";
import { Glass } from "@inkling/ui";
import {
  kindToken,
  parseSearchDate,
  type ParsedSearch,
  setSearchToken,
} from "@inkling/ingestion/search-query";
import * as stylex from "@stylexjs/stylex";
import { useQuery } from "@tanstack/react-query";
import { color, font, kindColor, motion, radius, space, text } from "@inkling/ui/tokens.stylex";
import { libraryQuery } from "../queryClient.ts";

const kinds: { kind: SearchKind; label: string }[] = [
  { kind: "Image", label: "Images" },
  { kind: "Screenshot", label: "Screenshots" },
  { kind: "Article", label: "Articles" },
  { kind: "Note", label: "Notes" },
  { kind: "Quote", label: "Quotes" },
  { kind: "PDF", label: "PDFs" },
  { kind: "Video", label: "Videos" },
  { kind: "Post", label: "Posts" },
  { kind: "Book", label: "Books" },
  { kind: "File", label: "Files" },
];

const dates = [
  { token: "date:today", label: "Today", control: "browse-today" },
  { token: "date:this-week", label: "This week", control: "browse-this-week" },
  { token: "date:this-month", label: "This month", control: "browse-this-month" },
] as const;

const sameDate = (token: string, parsed: ParsedSearch) => {
  const date = JSON.stringify(parseSearchDate(token.slice("date:".length)));
  return parsed.filters.dates.some((chosen) => JSON.stringify(chosen) === date);
};

const presentKinds = libraryQuery(
  ["search", "kinds"],
  (client) => client.searchKinds({}),
  (change) => change._tag === "ItemsChanged" || change._tag === "ItemsRemoved",
);

/**
 * Under the focused search field while it holds no words: a chip per kind the library
 * holds and a few saved-date chips. Each writes the token it stands for into the
 * field, so the grammar is on view without being required; a chosen chip clears it.
 */
export function BrowsePanel({
  query,
  parsed,
  onQuery,
  onEscape,
}: {
  query: string;
  parsed: ParsedSearch;
  onQuery: (query: string) => void;
  /** Escape on a chip closes search as it does in the field. */
  onEscape: (chip: HTMLElement) => void;
}) {
  const present = useQuery(presentKinds).data;
  const shown = present ? kinds.filter(({ kind }) => present.includes(kind)) : [];
  return (
    <Glass
      role="group"
      aria-label="Browse"
      // A press anywhere here, chips included, leaves focus in the field; Tab still reaches the chips.
      onMouseDown={(event) => event.preventDefault()}
      onKeyDown={(event) => {
        if (event.key === "Escape" && event.target instanceof HTMLElement) onEscape(event.target);
      }}
      style={styles.panel}
    >
      {shown.length > 0 && (
        <div {...stylex.props(styles.row)}>
          {shown.map(({ kind, label }) => {
            const chosen = parsed.filters.kinds.includes(kind);
            return (
              <button
                key={kind}
                type="button"
                aria-pressed={chosen}
                data-control={`browse-${kindToken[kind].slice("type:".length)}`}
                onClick={() =>
                  onQuery(setSearchToken(query, "kind", chosen ? null : kindToken[kind]))
                }
                {...stylex.props(styles.chip, chosen && styles.chosen)}
              >
                <span {...stylex.props(styles.dot, dots[kind])} />
                {label}
              </button>
            );
          })}
        </div>
      )}
      <div {...stylex.props(styles.row)}>
        {dates.map(({ token, label, control }) => {
          const chosen = sameDate(token, parsed);
          return (
            <button
              key={token}
              type="button"
              aria-pressed={chosen}
              data-control={control}
              onClick={() => onQuery(setSearchToken(query, "date", chosen ? null : token))}
              {...stylex.props(styles.chip, chosen && styles.chosen)}
            >
              {label}
            </button>
          );
        })}
      </div>
      <p {...stylex.props(styles.hint)}>
        You can also type type:pdf, site:example.com or date:last-week
      </p>
    </Glass>
  );
}

const enter = stylex.keyframes({
  from: { opacity: 0, transform: "translateY(-4px)" },
  to: { opacity: 1, transform: "none" },
});

const styles = stylex.create({
  panel: {
    position: "absolute",
    top: "calc(100% + 8px)",
    left: 0,
    right: 0,
    display: "flex",
    flexDirection: "column",
    gap: space.s2,
    padding: space.s3,
    borderRadius: radius.panel,
    animationName: enter,
    animationDuration: motion.reveal,
    animationTimingFunction: motion.enter,
    animationDelay: { default: "120ms", "@media (prefers-reduced-motion: reduce)": "0s" },
    animationFillMode: "backwards",
  },
  row: { display: "flex", flexWrap: "wrap", gap: "6px" },
  chip: {
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    height: "26px",
    paddingInline: "10px",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    borderRadius: radius.round,
    backgroundColor: { default: "transparent", ":hover": color.overlayHover },
    color: { default: color.inkSoft, ":hover": color.ink },
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: "16px",
    whiteSpace: "nowrap",
    cursor: "pointer",
    transitionProperty: "background-color, border-color, color",
    transitionDuration: motion.micro,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "1px",
  },
  chosen: {
    borderColor: color.accent,
    backgroundColor: { default: color.accentSoft, ":hover": color.accentSoft },
    color: color.ink,
  },
  dot: { width: "6px", height: "6px", borderRadius: radius.round, flexShrink: 0 },
  hint: {
    margin: 0,
    paddingTop: space.s1,
    fontFamily: font.mono,
    fontSize: text.xs,
    lineHeight: "14px",
    color: color.muted,
  },
});

// Each kind's dot in the hue the Settings breakdown paints it; a screenshot is an image.
const dots = stylex.create({
  Image: { backgroundColor: kindColor.image },
  Screenshot: { backgroundColor: kindColor.image },
  Article: { backgroundColor: kindColor.article },
  Note: { backgroundColor: kindColor.note },
  Quote: { backgroundColor: kindColor.quote },
  PDF: { backgroundColor: kindColor.pdf },
  Video: { backgroundColor: kindColor.video },
  Post: { backgroundColor: kindColor.post },
  Book: { backgroundColor: kindColor.book },
  File: { backgroundColor: kindColor.file },
});
