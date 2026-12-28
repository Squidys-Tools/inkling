import {
  ArrowUpRightIcon,
  ChevronLeftIcon,
  ChevronRightIcon,
  Icon,
  SearchIcon,
} from "inkling-ui/icons";
import * as stylex from "@stylexjs/stylex";
import { color, font, motion, radius, space, text } from "inkling-ui/tokens.stylex";
import { useQuery } from "@tanstack/react-query";
import { useDeferredValue, useMemo, useState } from "react";
import { desktop } from "../desktop.ts";
import { sanitizeExternalHref } from "../library/assets.ts";
import { ScrollArea } from "../reader/ScrollArea.tsx";
import { LicenseFilter } from "./LicenseFilter.tsx";
import {
  ecosystemCounts,
  filterLicenses,
  licenseCounts,
  type BomComponent,
  type BomDocument,
  type BomEcosystem,
  type BomEcosystemFilter,
} from "./licenseList.ts";
import { Panel, PanelBody, settingsText } from "./parts.tsx";

const ECOSYSTEM_TABS: ReadonlyArray<{ id: BomEcosystemFilter; label: string }> = [
  { id: "all", label: "All" },
  { id: "rust", label: "Rust" },
  { id: "javascript", label: "Web" },
  { id: "asset", label: "Assets" },
];

const ECOSYSTEM_LABELS: Record<BomEcosystem, string> = {
  rust: "Rust",
  javascript: "Web",
  asset: "Asset",
};

export function LicensesPanel({ onBack, onClose }: { onBack: () => void; onClose: () => void }) {
  // Fetched from the offline build-time bom.json asset so notices stay out of the main JS bundle.
  const { data: bom, status } = useQuery({
    queryKey: ["bom"],
    queryFn: async () => {
      const response = await fetch(new URL("bom.json", document.baseURI));
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      return (await response.json()) as BomDocument;
    },
    staleTime: Infinity,
  });

  const [query, setQuery] = useState("");
  const [ecosystem, setEcosystem] = useState<BomEcosystemFilter>("all");
  const [openId, setOpenId] = useState<string | null>(null);
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  const deferredQuery = useDeferredValue(query);

  const entries = bom?.components;
  const countsByEco = useMemo(
    () => (entries ? (bom?.ecosystems ?? ecosystemCounts(entries)) : null),
    [bom, entries],
  );
  const spdxCounts = useMemo(
    () => (entries ? licenseCounts(entries, ecosystem) : []),
    [entries, ecosystem],
  );
  const shown = useMemo(
    () => (entries ? filterLicenses(entries, deferredQuery, picked, ecosystem) : undefined),
    [entries, deferredQuery, picked, ecosystem],
  );
  const total = entries?.length;

  const handleEcosystemChange = (next: BomEcosystemFilter) => {
    setEcosystem(next);
    setPicked(new Set());
    setOpenId(null);
  };

  return (
    <Panel
      title="Open source licenses"
      note={
        bom
          ? `inkling ${bom.appVersion} ships with ${bom.ecosystems.rust} Rust crates, ${bom.ecosystems.javascript} web packages, and ${bom.ecosystems.asset} asset attributions.`
          : "inkling is built on open source Rust crates, web packages, and assets. Their notices travel offline with the app."
      }
      before={
        <button
          type="button"
          data-control="licenses-back"
          onClick={onBack}
          {...stylex.props(styles.back)}
        >
          <Icon icon={ChevronLeftIcon} size={14} />
          General
        </button>
      }
      onClose={onClose}
    >
      <div {...stylex.props(styles.controlsStack)}>
        <div role="tablist" aria-label="Filter by ecosystem" {...stylex.props(styles.tabs)}>
          {ECOSYSTEM_TABS.map((tab) => {
            const count =
              tab.id === "all" ? total : countsByEco ? countsByEco[tab.id] : undefined;
            const active = ecosystem === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                role="tab"
                aria-selected={active}
                disabled={!entries}
                onClick={() => handleEcosystemChange(tab.id)}
                {...stylex.props(styles.tab, active && styles.tabActive)}
              >
                <span>{tab.label}</span>
                {count !== undefined && (
                  <span {...stylex.props(styles.tabCount, active && styles.tabCountActive)}>
                    {count}
                  </span>
                )}
              </button>
            );
          })}
        </div>
        <div {...stylex.props(styles.toolbar)}>
          <span {...stylex.props(settingsText.mono, styles.tally)}>
            {status === "pending" && "Loading…"}
            {shown &&
              (shown.length === total
                ? `${total} components`
                : `${shown.length} of ${total} components`)}
          </span>
          <LicenseFilter
            counts={spdxCounts}
            selected={picked}
            onChange={setPicked}
            disabled={!entries}
          />
          <label {...stylex.props(styles.search)}>
            <Icon icon={SearchIcon} size={14} />
            <input
              type="search"
              data-control="license-search"
              placeholder="Name, version, or SPDX"
              aria-label="Search licenses"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              disabled={!entries}
              {...stylex.props(styles.searchInput)}
            />
          </label>
        </div>
      </div>
      <PanelBody>
        {status === "error" && (
          <p {...stylex.props(settingsText.body, styles.empty)}>
            The bill of materials didn’t load. Open this page again to retry.
          </p>
        )}
        {shown?.length === 0 && (
          <p {...stylex.props(settingsText.body, styles.empty)}>
            {query.trim() ? `Nothing matches “${query}”.` : "No components match the active filters."}
          </p>
        )}
        {shown && shown.length > 0 && (
          <ul {...stylex.props(styles.list)}>
            {shown.map((entry) => (
              <Notice
                key={entry.id}
                entry={entry}
                open={openId === entry.id}
                onToggle={() => setOpenId(openId === entry.id ? null : entry.id)}
              />
            ))}
          </ul>
        )}
      </PanelBody>
    </Panel>
  );
}

function Notice({
  entry,
  open,
  onToggle,
}: {
  entry: BomComponent;
  open: boolean;
  onToggle: () => void;
}) {
  const safeSourceUrl = sanitizeExternalHref(entry.sourceUrl);
  return (
    <li {...stylex.props(styles.notice)}>
      <div {...stylex.props(styles.noticeRow)}>
        {/* oxlint-disable-next-line inkling/named-control -- a license notice is reference text, not a library or window action. */}
        <button
          type="button"
          aria-expanded={open}
          onClick={onToggle}
          {...stylex.props(styles.noticeButton)}
        >
          <span {...stylex.props(styles.chevron, open && styles.chevronOpen)}>
            <Icon icon={ChevronRightIcon} size={13} />
          </span>
          <span {...stylex.props(styles.name)}>{entry.name}</span>
          <span
            {...stylex.props(
              styles.ecoBadge,
              entry.ecosystem === "rust" && styles.ecoRust,
              entry.ecosystem === "javascript" && styles.ecoWeb,
              entry.ecosystem === "asset" && styles.ecoAsset,
            )}
          >
            {ECOSYSTEM_LABELS[entry.ecosystem]}
          </span>
          {entry.version && (
            <span {...stylex.props(settingsText.mono, styles.version)}>v{entry.version}</span>
          )}
          <span {...stylex.props(styles.licensePill)}>{entry.license}</span>
        </button>
        {safeSourceUrl && (
          // oxlint-disable-next-line inkling/named-control -- a license source link is reference text, not a library or window action.
          <a
            href={safeSourceUrl}
            target="_blank"
            rel="noopener noreferrer"
            aria-label={`${entry.name} source, opens in ${desktop ? "your browser" : "a new tab"}`}
            title={safeSourceUrl}
            onClick={(event) => {
              if (!desktop) return;
              event.preventDefault();
              void desktop.openExternal(safeSourceUrl);
            }}
            {...stylex.props(styles.source)}
          >
            <Icon icon={ArrowUpRightIcon} size={14} />
          </a>
        )}
      </div>
      {open && (
        <div {...stylex.props(styles.details)}>
          {entry.description && <p {...stylex.props(settingsText.body)}>{entry.description}</p>}
          {entry.noticeText ? (
            <div {...stylex.props(styles.textBox)}>
              <ScrollArea viewportStyle={styles.textViewport}>
                <pre {...stylex.props(styles.text)}>{entry.noticeText}</pre>
              </ScrollArea>
            </div>
          ) : (
            <p {...stylex.props(settingsText.body)}>
              {entry.ecosystem === "rust"
                ? "Licensed under the declared SPDX identifier. See the crate repository for full license text."
                : "This package ships without an embedded license file. Its source repository has the full text."}
            </p>
          )}
        </div>
      )}
    </li>
  );
}

const styles = stylex.create({
  back: {
    display: "inline-flex",
    alignItems: "center",
    alignSelf: "flex-start",
    gap: space.s1,
    marginTop: "-6px",
    marginLeft: "-8px",
    marginBottom: "2px",
    paddingBlock: space.s1,
    paddingLeft: "6px",
    paddingRight: "10px",
    borderWidth: 0,
    borderRadius: radius.round,
    backgroundColor: { default: "transparent", ":hover": color.overlayActive },
    color: { default: color.muted, ":hover": color.ink },
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: "16px",
    cursor: "pointer",
    transitionProperty: "background-color, color",
    transitionDuration: motion.micro,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
  },
  controlsStack: {
    display: "flex",
    flexDirection: "column",
    gap: "12px",
    marginBottom: "-12px",
  },
  tabs: {
    display: "flex",
    alignItems: "center",
    gap: "6px",
    flexWrap: "wrap",
  },
  tab: {
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    height: "30px",
    paddingInline: "11px",
    borderRadius: radius.round,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: { default: color.border, ":hover": color.borderStrong },
    backgroundColor: { default: "transparent", ":hover": color.overlayActive },
    color: { default: color.muted, ":hover": color.ink },
    fontFamily: font.body,
    fontSize: text.sm,
    fontWeight: 500,
    lineHeight: "16px",
    cursor: { default: "pointer", ":disabled": "default" },
    transitionProperty: "background-color, border-color, color",
    transitionDuration: motion.micro,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
  },
  tabActive: {
    borderColor: color.ink,
    backgroundColor: color.ink,
    color: color.frame,
  },
  tabCount: {
    fontFamily: font.mono,
    fontSize: text.xs,
    lineHeight: "14px",
    color: color.faint,
  },
  tabCountActive: {
    color: color.frame,
    opacity: 0.78,
  },
  toolbar: { display: "flex", alignItems: "center", gap: "10px", flexWrap: "wrap" },
  tally: { marginRight: "auto" },
  search: {
    display: "flex",
    alignItems: "center",
    gap: space.s2,
    width: "min(250px, 50%)",
    height: "34px",
    paddingInline: space.s3,
    borderRadius: radius.round,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: { default: color.borderStrong, ":focus-within": color.muted },
    color: color.muted,
    transitionProperty: "border-color",
    transitionDuration: motion.micro,
  },
  searchInput: {
    flex: "1 1 auto",
    minWidth: 0,
    padding: 0,
    borderWidth: 0,
    backgroundColor: "transparent",
    fontFamily: font.body,
    fontSize: text.md,
    lineHeight: "16px",
    color: color.ink,
    outline: "none",
    "::placeholder": { color: color.faint },
  },
  empty: { paddingInline: "2px", paddingBlock: space.s5 },
  list: { margin: 0, padding: 0, listStyle: "none" },
  notice: {
    borderBottomWidth: 1,
    borderBottomStyle: "solid",
    borderBottomColor: color.border,
    contentVisibility: "auto",
    containIntrinsicSize: "auto 45px",
  },
  noticeRow: { display: "flex", alignItems: "center", gap: space.s2 },
  noticeButton: {
    display: "flex",
    flex: "1 1 auto",
    alignItems: "center",
    gap: "8px",
    minWidth: 0,
    paddingInline: "2px",
    paddingBlock: "12px",
    borderWidth: 0,
    backgroundColor: "transparent",
    color: color.ink,
    textAlign: "left",
    cursor: "pointer",
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "-2px",
  },
  chevron: {
    display: "inline-flex",
    flex: "none",
    color: color.muted,
    transitionProperty: "transform",
    transitionDuration: motion.micro,
  },
  chevronOpen: { transform: "rotate(90deg)" },
  name: {
    minWidth: 0,
    overflow: "hidden",
    fontFamily: font.body,
    fontSize: "14px",
    lineHeight: "18px",
    fontWeight: 500,
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
  },
  ecoBadge: {
    flex: "none",
    paddingInline: "6px",
    paddingBlock: "1px",
    borderRadius: "6px",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    fontFamily: font.mono,
    fontSize: "10px",
    lineHeight: "14px",
    letterSpacing: "0.02em",
    textTransform: "uppercase",
    color: color.muted,
  },
  ecoRust: {
    borderColor: color.borderStrong,
    backgroundColor: color.surface,
    color: color.accentStrong,
  },
  ecoWeb: {
    backgroundColor: color.surface,
    color: color.inkSoft,
  },
  ecoAsset: {
    backgroundColor: color.overlayActive,
    color: color.muted,
  },
  version: {
    flex: "none",
    paddingInline: "6px",
    paddingBlock: "1px",
    borderRadius: "6px",
    backgroundColor: color.surface,
    fontSize: text.xs,
    lineHeight: "15px",
    color: color.muted,
  },
  licensePill: {
    minWidth: 0,
    maxWidth: "180px",
    marginLeft: "auto",
    overflow: "hidden",
    paddingInline: "8px",
    paddingBlock: "2px",
    borderRadius: radius.round,
    backgroundColor: color.overlayActive,
    fontFamily: font.mono,
    fontSize: text.xs,
    lineHeight: "15px",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    color: color.inkSoft,
  },
  source: {
    display: "inline-grid",
    placeItems: "center",
    width: "34px",
    height: "34px",
    flex: "none",
    borderRadius: "8px",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: { default: "transparent", ":hover": color.border },
    backgroundColor: { default: "transparent", ":hover": color.surface },
    color: { default: color.muted, ":hover": color.ink },
    transitionProperty: "background-color, color, border-color",
    transitionDuration: motion.micro,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "-2px",
  },
  details: {
    display: "flex",
    flexDirection: "column",
    gap: "10px",
    paddingTop: 0,
    paddingRight: "2px",
    paddingBottom: space.s4,
    paddingLeft: "25px",
  },
  textBox: {
    overflow: "hidden",
    borderRadius: "10px",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    backgroundColor: color.surface,
  },
  textViewport: {
    boxSizing: "border-box",
    maxHeight: "348px",
    paddingInline: space.s4,
    paddingBlock: "14px",
  },
  text: {
    margin: 0,
    fontFamily: font.mono,
    fontSize: text.xs,
    lineHeight: "17px",
    overflowWrap: "anywhere",
    whiteSpace: "pre-wrap",
    color: color.inkSoft,
  },
});
