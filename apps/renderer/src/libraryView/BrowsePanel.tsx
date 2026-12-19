import type { SearchKind } from "@inkling/contracts/item-kinds";
import { kindToken, searchChips, setSearchToken } from "@inkling/ingestion/search-query";
import * as stylex from "@stylexjs/stylex";
import { useQuery } from "@tanstack/react-query";
import { color, font, motion, radius, space, text } from "@inkling/ui/tokens.stylex";
import { libraryQuery } from "../queryClient.ts";
import { kindDots, kindLabels } from "./searchFilters.ts";

const dates = [
  { token: "date:today", label: "Today", control: "browse-today" },
  { token: "date:this-week", label: "This week", control: "browse-this-week" },
  { token: "date:this-month", label: "This month", control: "browse-this-month" },
] as const;

const browseOrder = Object.keys(kindLabels) as SearchKind[];

const presentKinds = libraryQuery(
  ["search", "kinds"],
  (client) => client.searchKinds({}),
  (change) => change._tag === "ItemsChanged" || change._tag === "ItemsRemoved",
);

// Rows of at most five chips, as even as the count allows: ten make 5 and 5, not 8 and 2.
function balancedRows<T>(items: readonly T[]) {
  const rows = Math.ceil(items.length / 5);
  const size = Math.ceil(items.length / Math.max(rows, 1));
  return Array.from({ length: rows }, (_, row) => items.slice(row * size, (row + 1) * size));
}

/**
 * Under the focused search field while it holds no words: a chip per kind the library
 * holds and a few saved-date chips. Each applies the token it stands for, which the
 * field then shows as a chip; one already applied reads as chosen and clears it.
 */
export function BrowsePanel({
  query,
  onQuery,
  onEscape,
}: {
  query: string;
  onQuery: (query: string) => void;
  /** Escape on a chip closes search as it does in the field. */
  onEscape: (chip: HTMLElement) => void;
}) {
  const present = useQuery(presentKinds).data ?? [];
  const applied = new Set(searchChips(query).chips.map((chip) => chip.token));
  const kinds = balancedRows(browseOrder.filter((kind) => present.includes(kind)));
  const chip = (token: string, field: "kind" | "date") => ({
    "aria-pressed": applied.has(token),
    onClick: () => onQuery(setSearchToken(query, field, applied.has(token) ? null : token)),
  });
  return (
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- the group only keeps focus in the search field and passes Escape on; each chip is a button.
    <div
      role="group"
      aria-label="Browse"
      // A press anywhere here, chips included, leaves focus in the field; Tab still reaches the chips.
      onMouseDown={(event) => event.preventDefault()}
      onKeyDown={(event) => {
        if (event.key === "Escape" && event.target instanceof HTMLElement) onEscape(event.target);
      }}
      {...stylex.props(styles.panel)}
    >
      {kinds.length > 0 && (
        <div {...stylex.props(styles.group)}>
          {kinds.map((row) => (
            <div key={row.join()} {...stylex.props(styles.row)}>
              {row.map((kind) => (
                <button
                  key={kind}
                  type="button"
                  data-control={`browse-${kindToken[kind].slice("type:".length)}`}
                  {...chip(kindToken[kind], "kind")}
                  {...stylex.props(styles.chip, applied.has(kindToken[kind]) && styles.chosen)}
                >
                  <span {...stylex.props(styles.dot, kindDots[kind])} />
                  {kindLabels[kind]}
                </button>
              ))}
            </div>
          ))}
        </div>
      )}
      <div {...stylex.props(styles.row, kinds.length > 0 && styles.dates)}>
        {dates.map(({ token, label, control }) => (
          <button
            key={token}
            type="button"
            data-control={control}
            {...chip(token, "date")}
            {...stylex.props(styles.chip, applied.has(token) && styles.chosen)}
          >
            {label}
          </button>
        ))}
      </div>
      <p {...stylex.props(styles.hint)}>
        Try <code {...stylex.props(styles.code)}>type:pdf</code>,{" "}
        <code {...stylex.props(styles.code)}>site:example.com</code> or{" "}
        <code {...stylex.props(styles.code)}>date:last-week</code>.
      </p>
    </div>
  );
}

const enter = stylex.keyframes({
  from: { opacity: 0, transform: "translateY(-4px)" },
  to: { opacity: 1, transform: "none" },
});

const styles = stylex.create({
  // Opaque, like the overhaul's other menus: chips stay legible over any card.
  panel: {
    position: "absolute",
    top: "calc(100% + 8px)",
    left: 0,
    right: 0,
    display: "flex",
    flexDirection: "column",
    padding: space.s3,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.borderStrong,
    borderRadius: radius.panel,
    backgroundColor: color.raised,
    boxShadow: `0 12px 32px ${color.shadow}`,
    animationName: enter,
    animationDuration: motion.reveal,
    animationTimingFunction: motion.enter,
    animationDelay: { default: "120ms", "@media (prefers-reduced-motion: reduce)": "0s" },
    animationFillMode: "backwards",
  },
  group: { display: "flex", flexDirection: "column", gap: "6px" },
  row: { display: "flex", flexWrap: "wrap", gap: "6px" },
  dates: {
    marginTop: space.s3,
    paddingTop: space.s3,
    borderTopWidth: 1,
    borderTopStyle: "solid",
    borderTopColor: color.border,
  },
  chip: {
    display: "inline-flex",
    alignItems: "center",
    gap: "7px",
    height: "28px",
    paddingInline: "11px",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    borderRadius: radius.round,
    backgroundColor: { default: "transparent", ":hover": color.overlayHover },
    color: { default: color.inkSoft, ":hover": color.ink },
    fontFamily: font.body,
    fontSize: text.md,
    lineHeight: "16px",
    whiteSpace: "nowrap",
    cursor: "pointer",
    transitionProperty: "background-color, border-color, color",
    transitionDuration: motion.micro,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "1px",
  },
  // Neutral, so the kind's dot keeps its own hue.
  chosen: {
    borderColor: color.inkSoft,
    backgroundColor: { default: color.overlayActive, ":hover": color.overlayActive },
    color: color.ink,
  },
  dot: { width: "6px", height: "6px", borderRadius: radius.round, flexShrink: 0 },
  hint: {
    margin: 0,
    marginTop: space.s3,
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: "16px",
    color: color.muted,
  },
  code: { fontFamily: font.mono, fontSize: text.xs, color: color.inkSoft },
});
