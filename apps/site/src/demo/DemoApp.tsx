import * as stylex from "@stylexjs/stylex";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  computeLaneCountWasm,
  initLayoutWasm,
  initSearchWasm,
  solveMasonryWasm,
  WasmDemoSearchIndex,
} from "inkling-wasm";
import { paintColor as c } from "../tokens.stylex.ts";
import { media, site } from "../landing/site.stylex.ts";
import { LiveBlot } from "../pages/LiveBlot.tsx";
import { picture } from "../media.ts";
import {
  INITIAL_COLLECTIONS,
  INITIAL_ITEMS,
  type DemoCollection,
  type DemoItem,
  type DemoKind,
} from "./demoData.ts";

const KIND_LABELS: Record<"all" | DemoKind, string> = {
  all: "All",
  image: "Images",
  note: "Notes",
  article: "Articles",
  quote: "Quotes",
  pdf: "PDFs",
};

type ViewScope = "everything" | "trash" | string;

function estimateHeight(item: DemoItem, laneWidth: number): number {
  if (item.image) {
    const imgH = Math.round(laneWidth / (item.aspect ?? 1.33));
    return imgH + 74;
  }
  if (item.kind === "quote") return 196;
  if (item.kind === "pdf") return 176;
  if (item.kind === "article") return 192;
  return 172;
}

export function DemoApp({ fullScreen = false }: { fullScreen?: boolean }) {
  const [items, setItems] = useState<DemoItem[]>(INITIAL_ITEMS);
  const [collections] = useState<DemoCollection[]>(INITIAL_COLLECTIONS);
  const [scope, setScope] = useState<ViewScope>("everything");
  const [kindFilter, setKindFilter] = useState<"all" | DemoKind>("all");
  const [query, setQuery] = useState("");
  const [activeId, setActiveId] = useState<string | null>(null);
  const [composerOpen, setComposerOpen] = useState(false);
  const [draftKind, setDraftKind] = useState<"note" | "quote">("note");
  const [draftTitle, setDraftTitle] = useState("");
  const [draftBody, setDraftBody] = useState("");
  const [wasmReady, setWasmReady] = useState(false);
  const [gridWidth, setGridWidth] = useState(760);

  const gridRef = useRef<HTMLDivElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const indexRef = useRef<WasmDemoSearchIndex | null>(null);

  useEffect(() => {
    let alive = true;
    Promise.all([initLayoutWasm(), initSearchWasm()])
      .then(() => {
        if (!alive) return;
        indexRef.current = WasmDemoSearchIndex.create();
        setWasmReady(true);
      })
      .catch(() => {
        // Fallback path keeps filtering and CSS grid working if WASM fails to load.
      });
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    const idx = indexRef.current;
    if (!wasmReady || !idx) return;
    idx.clear();
    items.forEach((item, slot) => {
      if (item.archived) return;
      const haystack = [item.description, item.body ?? "", item.note, item.source ?? "", ...item.tags].join(" ");
      idx.upsert(slot, items.length - slot, item.title, haystack);
    });
  }, [items, wasmReady]);

  useEffect(() => {
    const el = gridRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const update = () => {
      const next = Math.max(240, Math.floor(el.clientWidth));
      setGridWidth(next);
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        if (composerOpen) setComposerOpen(false);
        else if (activeId) setActiveId(null);
        else if (query) setQuery("");
      } else if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        searchRef.current?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [activeId, composerOpen, query]);

  const activeCollection = collections.find((col) => col.id === scope) ?? null;

  const visibleItems = useMemo(() => {
    const runSearch = (needle: string): Set<string> => {
      const trimmed = needle.trim();
      if (!trimmed) return new Set(items.map((item) => item.id));
      const idx = indexRef.current;
      if (wasmReady && idx) {
        const slots = idx.search(trimmed, items.length);
        const ids = new Set<string>();
        for (const slot of slots) {
          const item = items[slot];
          if (item) ids.add(item.id);
        }
        return ids;
      }
      const lower = trimmed.toLowerCase();
      return new Set(
        items
          .filter((item) =>
            [item.title, item.description, item.note, item.source ?? "", ...item.tags]
              .join(" ")
              .toLowerCase()
              .includes(lower),
          )
          .map((item) => item.id),
      );
    };

    let list = items.filter((item) => (scope === "trash" ? Boolean(item.archived) : !item.archived));

    if (activeCollection) {
      if (activeCollection.kind === "pile") {
        list = list.filter((item) => item.piles.includes(activeCollection.id));
      } else {
        if (activeCollection.kindFilter) {
          list = list.filter((item) => item.kind === activeCollection.kindFilter);
        }
        if (activeCollection.query) {
          const allowed = runSearch(activeCollection.query);
          list = list.filter((item) => allowed.has(item.id));
        }
      }
    }

    if (kindFilter !== "all") {
      list = list.filter((item) => item.kind === kindFilter);
    }

    if (query.trim()) {
      const matched = runSearch(query);
      list = list.filter((item) => matched.has(item.id));
    }

    return list;
  }, [activeCollection, items, kindFilter, query, scope, wasmReady]);

  const masonry = useMemo(() => {
    const gap = 14;
    const minLane = 220;
    const lanes = wasmReady
      ? Math.max(1, computeLaneCountWasm(gridWidth, minLane, gap))
      : Math.max(1, Math.floor((gridWidth + gap) / (minLane + gap)));
    const laneWidth = (gridWidth - gap * (lanes - 1)) / lanes;
    const heights = new Float32Array(visibleItems.length);
    for (let i = 0; i < visibleItems.length; i += 1) {
      heights[i] = estimateHeight(visibleItems[i]!, laneWidth);
    }
    if (wasmReady) {
      return solveMasonryWasm(heights, gridWidth, lanes, gap);
    }
    const colY = new Float32Array(lanes);
    const placements = new Float32Array(visibleItems.length * 6);
    for (let i = 0; i < visibleItems.length; i += 1) {
      let best = 0;
      for (let lane = 1; lane < lanes; lane += 1) {
        if (colY[lane]! < colY[best]!) best = lane;
      }
      const x = best * (laneWidth + gap);
      const y = colY[best]!;
      const h = heights[i]!;
      placements[i * 6] = i;
      placements[i * 6 + 1] = best;
      placements[i * 6 + 2] = x;
      placements[i * 6 + 3] = y;
      placements[i * 6 + 4] = laneWidth;
      placements[i * 6 + 5] = h;
      colY[best] = y + h + gap;
    }
    let totalHeight = 0;
    for (let lane = 0; lane < lanes; lane += 1) {
      totalHeight = Math.max(totalHeight, colY[lane]!);
    }
    return { totalHeight: Math.max(0, totalHeight - gap), placements };
  }, [gridWidth, visibleItems, wasmReady]);

  const activeItem = items.find((item) => item.id === activeId) ?? null;
  const activeCount = items.filter((item) => !item.archived).length;
  const trashCount = items.filter((item) => item.archived).length;

  const saveDraft = () => {
    const title = draftTitle.trim();
    const body = draftBody.trim();
    if (!title && !body) return;
    const created: DemoItem = {
      id: `user-${Date.now()}`,
      kind: draftKind,
      title: title || (draftKind === "quote" ? `“${body}”` : "Untitled note"),
      description: body || title,
      body: body || title,
      source: draftKind === "quote" ? "Saved quote" : "Quick note",
      note: "",
      tags: ["new", draftKind],
      piles: activeCollection?.kind === "pile" ? [activeCollection.id] : [],
    };
    setItems((prev) => [created, ...prev]);
    setDraftTitle("");
    setDraftBody("");
    setComposerOpen(false);
  };

  const updateNote = (id: string, nextNote: string) => {
    setItems((prev) => prev.map((item) => (item.id === id ? { ...item, note: nextNote } : item)));
  };

  const toggleArchive = (id: string) => {
    setItems((prev) =>
      prev.map((item) => (item.id === id ? { ...item, archived: !item.archived } : item)),
    );
    setActiveId(null);
  };

  const scopeTitle =
    scope === "everything"
      ? "Everything"
      : scope === "trash"
        ? "Trash"
        : (activeCollection?.name ?? "Everything");

  return (
    <div {...stylex.props(s.shell, fullScreen && s.shellFull)}>
      <aside aria-label="Library navigation" {...stylex.props(s.sidebar)}>
        <div {...stylex.props(s.brand)}>
          <LiveBlot
            pose={{
              state: "inkling-drift",
              expression: query.trim() || activeId ? "curieux" : "neutre",
            }}
            size={28}
            tone="cream"
          />
          <span {...stylex.props(s.brandWord)}>inkling</span>
          <button
            type="button"
            onClick={() => setComposerOpen(true)}
            {...stylex.props(s.addBtn)}
          >
            + Add
          </button>
        </div>

        <button
          type="button"
          onClick={() => {
            setScope("everything");
            setActiveId(null);
          }}
          {...stylex.props(s.navItem, scope === "everything" && s.navActive)}
        >
          <span>Everything</span>
          <span {...stylex.props(s.count)}>{activeCount}</span>
        </button>

        <div {...stylex.props(s.navLabel)}>Piles &amp; Trails</div>
        {collections.map((col) => (
          <button
            key={col.id}
            type="button"
            onClick={() => {
              setScope(col.id);
              setActiveId(null);
            }}
            {...stylex.props(s.navItem, scope === col.id && s.navActive)}
          >
            <span {...stylex.props(s.navRow)}>
              <span
                aria-hidden="true"
                {...stylex.props(s.pillDot, col.kind === "trail" && s.trailDot)}
              />
              <span>{col.name}</span>
            </span>
            <span {...stylex.props(s.kindHint)}>{col.kind === "trail" ? "Trail" : "Pile"}</span>
          </button>
        ))}

        <div {...stylex.props(s.sidebarFooter)}>
          <button
            type="button"
            onClick={() => {
              setScope("trash");
              setActiveId(null);
            }}
            {...stylex.props(s.navItem, scope === "trash" && s.navActive)}
          >
            <span>Trash</span>
            <span {...stylex.props(s.count)}>{trashCount}</span>
          </button>
        </div>
      </aside>

      <div {...stylex.props(s.main)}>
        <div {...stylex.props(s.topbar)}>
          <div {...stylex.props(s.titleGroup)}>
            <strong {...stylex.props(s.scopeTitle)}>{scopeTitle}</strong>
            <span {...stylex.props(s.scopeCount)}>{visibleItems.length} items</span>
          </div>
          <label {...stylex.props(s.searchBox)}>
            <span {...stylex.props(s.srOnly)}>Search sample library</span>
            <input
              ref={searchRef}
              type="search"
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setActiveId(null);
              }}
              placeholder={`Search ${scopeTitle}… (try “kyoto” or “moon”)`}
              {...stylex.props(s.searchInput)}
            />
            {query && (
              <button
                type="button"
                onClick={() => setQuery("")}
                aria-label="Clear search"
                {...stylex.props(s.clearBtn)}
              >
                ×
              </button>
            )}
          </label>
        </div>

        <div role="tablist" aria-label="Filter by kind" {...stylex.props(s.tabs)}>
          {(Object.keys(KIND_LABELS) as Array<"all" | DemoKind>).map((kind) => (
            <button
              key={kind}
              type="button"
              role="tab"
              aria-selected={kindFilter === kind}
              onClick={() => setKindFilter(kind)}
              {...stylex.props(s.tab, kindFilter === kind && s.tabActive)}
            >
              {KIND_LABELS[kind]}
            </button>
          ))}
        </div>

        {activeItem ? (
          <div {...stylex.props(s.detailWrap)}>
            <div {...stylex.props(s.detailPane)}>
              <div {...stylex.props(s.detailHeader)}>
                <button
                  type="button"
                  onClick={() => setActiveId(null)}
                  {...stylex.props(s.ghostBtn)}
                >
                  ← Back
                </button>
                <span {...stylex.props(s.eyebrow)}>{activeItem.kind.toUpperCase()}</span>
                <button
                  type="button"
                  onClick={() => toggleArchive(activeItem.id)}
                  {...stylex.props(s.ghostBtn)}
                >
                  {activeItem.archived ? "Restore" : "Trash"}
                </button>
              </div>
              {activeItem.image ? (
                <div {...stylex.props(s.detailMedia)}>
                  <img
                    {...picture(activeItem.image, "640px")}
                    alt={activeItem.title}
                    {...stylex.props(s.detailImage)}
                  />
                </div>
              ) : null}
              <h3 {...stylex.props(s.detailTitle)}>{activeItem.title}</h3>
              <p {...stylex.props(s.detailBody)}>{activeItem.body ?? activeItem.description}</p>
            </div>
            <div {...stylex.props(s.inspector)}>
              <div {...stylex.props(s.eyebrow)}>INSPECTOR</div>
              {activeItem.source && (
                <div {...stylex.props(s.metaRow)}>
                  <span {...stylex.props(s.metaKey)}>Source</span>
                  <span {...stylex.props(s.metaVal)}>{activeItem.source}</span>
                </div>
              )}
              <label {...stylex.props(s.noteLabel)}>
                <span {...stylex.props(s.metaKey)}>Margin note</span>
                <textarea
                  value={activeItem.note}
                  onChange={(e) => updateNote(activeItem.id, e.target.value)}
                  placeholder="Add a private margin note…"
                  rows={4}
                  {...stylex.props(s.noteArea)}
                />
              </label>
            </div>
          </div>
        ) : (
          <div {...stylex.props(s.canvas)}>
            {visibleItems.length === 0 ? (
              <div {...stylex.props(s.empty)}>
                <p {...stylex.props(s.emptyTitle)}>No matching items</p>
                <p {...stylex.props(s.emptyHint)}>
                  Try searching for “kyoto”, “wave”, “seneca”, or clear your filters.
                </p>
              </div>
            ) : (
              <div
                ref={gridRef}
                style={{ height: `${Math.ceil(masonry.totalHeight)}px` }}
                {...stylex.props(s.masonry)}
              >
                {visibleItems.map((item, i) => {
                  const baseIdx = i * 6;
                  const x = masonry.placements[baseIdx + 2] ?? 0;
                  const y = masonry.placements[baseIdx + 3] ?? 0;
                  const width = masonry.placements[baseIdx + 4] ?? 240;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => setActiveId(item.id)}
                      style={{
                        transform: `translate3d(${x}px, ${y}px, 0)`,
                        width: `${width}px`,
                      }}
                      {...stylex.props(s.card)}
                    >
                      {item.image ? (
                        <img
                          {...picture(item.image, "360px")}
                          alt={item.title}
                          loading="lazy"
                          {...stylex.props(s.cardImg)}
                        />
                      ) : null}
                      <div {...stylex.props(s.cardBody)}>
                        <span {...stylex.props(s.cardKind)}>{item.kind}</span>
                        <strong
                          {...stylex.props(s.cardTitle, item.kind === "quote" && s.quoteTitle)}
                        >
                          {item.title}
                        </strong>
                        <span {...stylex.props(s.cardDesc)}>{item.description}</span>
                      </div>
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        )}
      </div>

      {composerOpen && (
        <div role="dialog" aria-modal="true" aria-label="Add to library" {...stylex.props(s.scrim)}>
          <div {...stylex.props(s.modal)}>
            <div {...stylex.props(s.modalHead)}>
              <strong>Save to library</strong>
              <div {...stylex.props(s.kindSwitch)}>
                <button
                  type="button"
                  onClick={() => setDraftKind("note")}
                  {...stylex.props(s.tab, draftKind === "note" && s.tabActive)}
                >
                  Note
                </button>
                <button
                  type="button"
                  onClick={() => setDraftKind("quote")}
                  {...stylex.props(s.tab, draftKind === "quote" && s.tabActive)}
                >
                  Quote
                </button>
              </div>
            </div>
            <input
              type="text"
              value={draftTitle}
              onChange={(e) => setDraftTitle(e.target.value)}
              placeholder={draftKind === "quote" ? "Quote text…" : "Title…"}
              {...stylex.props(s.modalInput)}
            />
            <textarea
              value={draftBody}
              onChange={(e) => setDraftBody(e.target.value)}
              placeholder={draftKind === "quote" ? "Author or source…" : "Write your note…"}
              rows={4}
              {...stylex.props(s.noteArea)}
            />
            <div {...stylex.props(s.modalFoot)}>
              <button
                type="button"
                onClick={() => setComposerOpen(false)}
                {...stylex.props(s.ghostBtn)}
              >
                Cancel
              </button>
              <button type="button" onClick={saveDraft} {...stylex.props(s.saveBtn)}>
                Save item
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

const s = stylex.create({
  shell: {
    display: "grid",
    gridTemplateColumns: { default: "220px minmax(0, 1fr)", [media.tablet]: "minmax(0, 1fr)" },
    height: "640px",
    backgroundColor: "#141311",
    color: c.cream,
    fontFamily: site.sans,
    position: "relative",
    textAlign: "left",
  },
  shellFull: {
    height: "calc(100svh - 76px)",
    minHeight: "600px",
  },
  sidebar: {
    display: { default: "flex", [media.tablet]: "none" },
    flexDirection: "column",
    gap: "4px",
    padding: "14px 12px",
    backgroundColor: "#100f0e",
    borderRightWidth: "1px",
    borderRightStyle: "solid",
    borderRightColor: c.white07,
  },
  brand: {
    display: "flex",
    alignItems: "center",
    gap: "8px",
    padding: "2px 6px 12px",
  },
  brandWord: {
    fontFamily: site.sans,
    fontWeight: 700,
    fontSize: "16px",
    letterSpacing: "-0.02em",
    color: c.cream,
    marginRight: "auto",
  },
  addBtn: {
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.cream18,
    backgroundColor: "rgba(255,255,255,0.06)",
    color: c.cream,
    borderRadius: "8px",
    padding: "4px 10px",
    fontSize: "12px",
    fontWeight: 600,
    cursor: "pointer",
  },
  navLabel: {
    fontSize: "10.5px",
    fontFamily: site.mono,
    textTransform: "uppercase",
    letterSpacing: "0.08em",
    color: c.cream55,
    padding: "12px 8px 4px",
  },
  navItem: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: "8px",
    width: "100%",
    padding: "7px 10px",
    borderRadius: "8px",
    borderWidth: 0,
    backgroundColor: "transparent",
    color: c.cream72,
    fontSize: "13px",
    cursor: "pointer",
    textAlign: "left",
  },
  navActive: {
    backgroundColor: "rgba(255,255,255,0.09)",
    color: c.cream,
    fontWeight: 600,
  },
  navRow: { display: "inline-flex", alignItems: "center", gap: "8px", minWidth: 0 },
  pillDot: {
    width: "8px",
    height: "8px",
    borderRadius: "2px",
    backgroundColor: c.peach,
    flexShrink: 0,
  },
  trailDot: { borderRadius: "50%", backgroundColor: "#7cc8a2" },
  kindHint: { fontFamily: site.mono, fontSize: "10px", color: c.cream55 },
  count: { fontFamily: site.mono, fontSize: "11px", color: c.cream55 },
  sidebarFooter: { marginTop: "auto", paddingTop: "8px" },
  main: {
    display: "flex",
    flexDirection: "column",
    minWidth: 0,
    minHeight: 0,
    backgroundColor: "#171614",
  },
  topbar: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: "12px",
    padding: "12px 18px",
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.white07,
    flexWrap: "wrap",
  },
  titleGroup: { display: "flex", alignItems: "baseline", gap: "8px" },
  scopeTitle: { fontSize: "15px", fontWeight: 600, color: c.cream },
  scopeCount: { fontFamily: site.mono, fontSize: "11px", color: c.cream55 },
  searchBox: {
    position: "relative",
    display: "flex",
    alignItems: "center",
    flexGrow: 1,
    maxWidth: "360px",
  },
  srOnly: {
    position: "absolute",
    width: "1px",
    height: "1px",
    overflow: "hidden",
    clipPath: "inset(50%)",
  },
  searchInput: {
    width: "100%",
    padding: "7px 28px 7px 12px",
    borderRadius: "8px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.cream18,
    backgroundColor: "#100f0e",
    color: c.cream,
    fontSize: "13px",
    outline: "none",
  },
  clearBtn: {
    position: "absolute",
    right: "6px",
    borderWidth: 0,
    backgroundColor: "transparent",
    color: c.cream55,
    fontSize: "16px",
    cursor: "pointer",
  },
  tabs: {
    display: "flex",
    gap: "6px",
    padding: "8px 18px",
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.white07,
    overflowX: "auto",
  },
  tab: {
    borderWidth: 0,
    borderRadius: "999px",
    padding: "4px 11px",
    backgroundColor: "transparent",
    color: c.cream72,
    fontSize: "12px",
    cursor: "pointer",
    whiteSpace: "nowrap",
  },
  tabActive: {
    backgroundColor: "rgba(255,255,255,0.12)",
    color: c.cream,
    fontWeight: 600,
  },
  canvas: {
    flexGrow: 1,
    minHeight: 0,
    overflowY: "auto",
    padding: "16px 18px 28px",
  },
  masonry: { position: "relative", width: "100%" },
  card: {
    position: "absolute",
    top: 0,
    left: 0,
    display: "flex",
    flexDirection: "column",
    overflow: "hidden",
    borderRadius: "12px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.white07,
    backgroundColor: "#1f1d1a",
    color: c.cream,
    padding: 0,
    cursor: "pointer",
    textAlign: "left",
    transitionProperty: "border-color, background-color",
    transitionDuration: "0.18s",
  },
  cardImg: {
    display: "block",
    width: "100%",
    height: "auto",
    objectFit: "cover",
  },
  cardBody: {
    display: "flex",
    flexDirection: "column",
    gap: "6px",
    padding: "12px 14px 14px",
  },
  cardKind: {
    fontFamily: site.mono,
    fontSize: "10px",
    textTransform: "uppercase",
    letterSpacing: "0.08em",
    color: c.peach,
  },
  cardTitle: { fontSize: "13.5px", lineHeight: 1.35, color: c.cream },
  quoteTitle: { fontFamily: site.serif, fontStyle: "italic", fontWeight: 500, fontSize: "14.5px" },
  cardDesc: {
    fontSize: "12px",
    lineHeight: 1.45,
    color: c.cream72,
    display: "-webkit-box",
    overflow: "hidden",
  },
  empty: { padding: "64px 20px", textAlign: "center" },
  emptyTitle: { fontSize: "16px", fontWeight: 600, margin: 0 },
  emptyHint: { fontSize: "13px", color: c.cream55, marginTop: "8px" },
  detailWrap: {
    display: "grid",
    gridTemplateColumns: { default: "minmax(0, 1fr) 260px", [media.tablet]: "minmax(0, 1fr)" },
    flexGrow: 1,
    minHeight: 0,
    overflowY: "auto",
  },
  detailPane: {
    padding: "18px 24px 28px",
    display: "flex",
    flexDirection: "column",
    gap: "14px",
  },
  detailHeader: { display: "flex", alignItems: "center", justifyContent: "space-between", gap: "8px" },
  detailMedia: {
    borderRadius: "10px",
    overflow: "hidden",
    backgroundColor: "#100f0e",
    maxHeight: "320px",
    display: "flex",
    justifyContent: "center",
  },
  detailImage: { maxWidth: "100%", maxHeight: "320px", objectFit: "contain", display: "block" },
  detailTitle: { margin: 0, fontSize: "20px", lineHeight: 1.25, color: c.cream },
  detailBody: {
    margin: 0,
    fontSize: "14px",
    lineHeight: 1.65,
    color: c.cream72,
    whiteSpace: "pre-line",
  },
  inspector: {
    padding: "18px 16px",
    borderLeftWidth: "1px",
    borderLeftStyle: "solid",
    borderLeftColor: c.white07,
    backgroundColor: "#12110f",
    display: "flex",
    flexDirection: "column",
    gap: "12px",
  },
  eyebrow: {
    fontFamily: site.mono,
    fontSize: "10.5px",
    letterSpacing: "0.08em",
    color: c.cream55,
  },
  metaRow: { display: "flex", flexDirection: "column", gap: "2px" },
  metaKey: { fontSize: "11px", color: c.cream55 },
  metaVal: { fontSize: "12.5px", color: c.cream },
  noteLabel: { display: "flex", flexDirection: "column", gap: "6px" },
  noteArea: {
    width: "100%",
    boxSizing: "border-box",
    padding: "10px",
    borderRadius: "8px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.cream18,
    backgroundColor: "#1a1816",
    color: c.cream,
    fontSize: "12.5px",
    fontFamily: site.sans,
    resize: "vertical",
  },
  ghostBtn: {
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.cream18,
    backgroundColor: "transparent",
    color: c.cream,
    borderRadius: "8px",
    padding: "5px 10px",
    fontSize: "12px",
    cursor: "pointer",
  },
  saveBtn: {
    borderWidth: 0,
    backgroundColor: c.peach,
    color: c.ink,
    borderRadius: "8px",
    padding: "6px 14px",
    fontSize: "12.5px",
    fontWeight: 650,
    cursor: "pointer",
  },
  scrim: {
    position: "absolute",
    inset: 0,
    backgroundColor: "rgba(0,0,0,0.62)",
    display: "grid",
    placeItems: "center",
    padding: "16px",
    zIndex: 10,
  },
  modal: {
    width: "min(440px, 100%)",
    padding: "18px",
    borderRadius: "14px",
    backgroundColor: "#1b1917",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.cream18,
    display: "flex",
    flexDirection: "column",
    gap: "12px",
  },
  modalHead: { display: "flex", alignItems: "center", justifyContent: "space-between" },
  kindSwitch: { display: "flex", gap: "4px" },
  modalInput: {
    width: "100%",
    boxSizing: "border-box",
    padding: "9px 11px",
    borderRadius: "8px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.cream18,
    backgroundColor: "#12110f",
    color: c.cream,
    fontSize: "13px",
  },
  modalFoot: { display: "flex", justifyContent: "flex-end", gap: "8px" },
});
