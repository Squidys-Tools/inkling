import { DownloadIcon, Icon, SidebarIcon } from "@inkling/ui/icons";
import * as stylex from "@stylexjs/stylex";
import { useQuery } from "@tanstack/react-query";
import { useNavigate, useRouterState } from "@tanstack/react-router";
import { type ComponentProps, useEffect } from "react";
import { srOnly } from "@inkling/ui";
import { cardColor, color, font, motion, radius, text } from "@inkling/ui/tokens.stylex";
import { loadScope, loadWholeScope, showScope, shownScope, useScope } from "../library/cards.ts";
import { scopeFromPath, scopeKey } from "../library/scope.ts";
import { search, useSearch } from "../library/search.ts";
import { runHandledCommand } from "../shell/commands.ts";
import { spacesStore, useSpace } from "../library/spaces.ts";
import { addSamples, sampleCountQuery } from "../onboarding/samples.ts";
import { WaysToSave } from "../onboarding/WaysToSave.tsx";
import { useSelector } from "@tanstack/react-store";
import { TrashHeader } from "./TrashHeader.tsx";
import { EmptyState } from "./EmptyState.tsx";
import { FilterRow } from "./FilterRow.tsx";
import { Grid } from "./Grid.tsx";
import { SamplesBanner } from "./SamplesBanner.tsx";
import { SearchBar } from "./SearchBar.tsx";
import { SelectionBar } from "./SelectionBar.tsx";
import { SearchHint, useRetireSearchHint } from "./SearchHint.tsx";
import { SpaceSearch } from "./SpaceSearch.tsx";
import { setSidebarOpen, useViewState } from "./viewState.ts";

/**
 * The library frame's content. It stays mounted under every page, so closing
 * an item comes back to the same scroll position; a page that covers it makes
 * it inert and stops it painting. It shows the scope of the last library route.
 */
export function LibraryHost({
  covered,
  sidebarCollapsed,
  painting = false,
}: {
  covered: boolean;
  sidebarCollapsed: boolean;
  painting?: boolean;
}) {
  const navigate = useNavigate();
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const routeScope = scopeFromPath(pathname);

  useEffect(() => {
    const next = scopeFromPath(pathname);
    if (next) showScope(next);
  }, [pathname]);

  const scope = useSelector(shownScope);
  const state = useScope(scope);
  const space = useSpace(scope._tag === "Space" ? scope.spaceId : null);
  const spacesLoaded = useSelector(spacesStore, (spaces) => spaces.loaded);
  // A Space deleted here or in another window leaves for Everything instead of an error.
  const spaceGone =
    scope._tag === "Space" &&
    ((spacesLoaded && !space) ||
      (state?.status === "error" && /^space not found/iu.test(state.error ?? "")));
  const leaveGoneSpace = spaceGone && routeScope?._tag === "Space";
  useEffect(() => {
    if (leaveGoneSpace) void navigate({ to: "/", search: true, replace: true });
  }, [leaveGoneSpace, navigate]);
  const query = useSearch((search) => search.query.trim());
  const results = useSearch((search) => search.results);
  const searchFailed = useSearch((search) => search.failed);
  const ran = useSearch((search) => search.ran);
  const focused = useViewState((view) => view.searchFocused);
  const samples = useQuery(sampleCountQuery).data ?? 0;
  useRetireSearchHint();

  const archive = scope._tag === "Archived";
  const searching = query !== "" && !archive;
  const ids = searching && results ? results : (state?.ids ?? []);
  const count = searching && results ? results.length : (state?.total ?? 0);
  const ready = searching
    ? results !== null || state?.status === "ready"
    : state?.status === "ready";
  const pinned = searching && !focused;
  // A Smart Space shows the search it runs, under the bar where a pinned search would sit.
  const smartSpace = !searching && !spaceGone && space?.kind === "smart" ? space : null;
  const viewName = archive ? "Trash" : (space?.name ?? "Everything");
  // A new scope or search starts a new grid at the top; anything else keeps the scroll. Typing
  // keeps the search's grid, so the cards still matching stay mounted between keystrokes, and
  // only scrolls it back to the top.
  const gridKey = searching ? `search:${results === null ? "" : "results"}` : scopeKey(scope);

  let empty: ComponentProps<typeof EmptyState> | null = null;
  if (ready && ids.length === 0) {
    if (searching)
      empty = {
        title: `No matches for “${query}”`,
        detail: "Try fewer words, or different ones.",
        action: {
          label: "Clear search",
          run: () => {
            search.clear();
            runHandledCommand("search");
          },
        },
      };
    else if (archive)
      empty = {
        title: "Trash is empty.",
        detail:
          "Items you move to the Trash wait here until you restore them or delete them for good.",
      };
    else if (space?.kind === "regular")
      empty = {
        title: `${space.name} is empty.`,
        detail: "Right-click anything in your library and choose Add to Space.",
      };
    else if (space)
      empty = {
        title: "Nothing matches yet.",
        detail: `Items that match ${space.name} appear here as you save them.`,
      };
    else
      empty = {
        title: "Nothing saved yet.",
        detail: "Save something and it appears here, ready to find by describing it.",
        icon: DownloadIcon,
        children: <WaysToSave />,
        action: { label: "Or add a few samples to try search on", run: () => void addSamples() },
      };
  }

  return (
    <section
      aria-label={viewName}
      inert={covered}
      {...stylex.props(styles.host, covered && !painting && styles.covered)}
    >
      {spaceGone ? null : state?.status === "error" && !searching ? (
        <EmptyState
          title="The library didn’t open."
          detail={state.error ?? "Something went wrong."}
          action={{ label: "Try again", run: () => void loadScope(scope) }}
        />
      ) : empty ? (
        <EmptyState {...empty} />
      ) : (
        <Grid
          key={gridKey}
          ids={ids}
          top={searching ? ran : undefined}
          header={
            archive && ready ? (
              <TrashHeader count={count} />
            ) : scope._tag === "Active" && !searching && ready && samples > 0 ? (
              <SamplesBanner />
            ) : undefined
          }
          addTile={scope._tag === "Active" && !searching && ready}
          pinnedOffset={pinned || smartSpace !== null}
          onNearEnd={() => {
            if (!searching) void loadScope(scope, "more");
          }}
          // Search results arrive whole; a scope is read a page at a time.
          loadAll={searching ? undefined : () => loadWholeScope(scope)}
        />
      )}
      {!empty && !spaceGone && <SelectionBar order={ids} scope={scope} />}

      <div {...stylex.props(styles.bar)}>
        {sidebarCollapsed && (
          // oxlint-disable-next-line inkling/named-control -- the `toggleSidebar` command opens and closes the sidebar.
          <button
            type="button"
            data-bench="sidebar-toggle"
            aria-label="Open sidebar"
            title="Open sidebar"
            aria-expanded={false}
            aria-controls="library-navigation"
            onClick={() => setSidebarOpen(true)}
            {...stylex.props(styles.openSidebar)}
          >
            <Icon icon={SidebarIcon} size={17} />
          </button>
        )}
        <SearchBar viewName={viewName} inLibrary={routeScope?._tag === "Active"} />
        {/* With samples left, their banner carries the hint. */}
        {scope._tag === "Active" && !searching && !focused && ids.length > 0 && samples === 0 && (
          <SearchHint />
        )}
      </div>

      {/* No count on zero results: the empty state already says so. */}
      {pinned && <FilterRow query={query} count={results?.length || null} />}

      {smartSpace && (
        <SpaceSearch
          key={smartSpace.id}
          space={smartSpace}
          count={state?.status === "ready" ? state.total : null}
        />
      )}

      {searching && searchFailed && (
        <p role="alert" {...stylex.props(styles.error, pinned && styles.errorBelowFilter)}>
          Search didn’t finish.
          <button
            data-control="retry-search"
            type="button"
            onClick={() => void search.rerun()}
            {...stylex.props(styles.retry)}
          >
            Try again
          </button>
        </p>
      )}

      {/* Screen readers hear the count of what the grid shows. */}
      <p role="status" {...stylex.props(srOnly)}>
        {ready ? `${count.toLocaleString()} ${count === 1 ? "item" : "items"}` : ""}
      </p>
    </section>
  );
}

const styles = stylex.create({
  host: {
    position: "absolute",
    inset: 0,
    overflow: "hidden",
  },
  // Covered by a page: kept in memory with its scroll, skipped by paint.
  covered: { contentVisibility: "hidden" },
  bar: {
    position: "absolute",
    top: "4px",
    left: "14px",
    right: "14px",
    height: "52px",
    zIndex: 3,
    pointerEvents: "none",
  },
  openSidebar: {
    position: "absolute",
    top: "9px",
    left: 0,
    display: "grid",
    placeItems: "center",
    width: "34px",
    height: "34px",
    padding: 0,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.glassEdge,
    borderRadius: "17px",
    backgroundColor: color.raised,
    boxShadow: `0 8px 24px ${color.shadow}`,
    color: { default: color.inkSoft, ":hover": color.ink },
    cursor: "pointer",
    pointerEvents: "auto",
    transform: { default: "none", ":active": "scale(0.96)" },
    transitionProperty: "color, transform",
    transitionDuration: motion.micro,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "2px",
  },
  error: {
    position: "absolute",
    top: "92px",
    left: "14px",
    zIndex: 3,
    display: "flex",
    alignItems: "center",
    gap: "8px",
    margin: 0,
    maxWidth: "calc(100% - 28px)",
    paddingBlock: "6px",
    paddingLeft: "12px",
    paddingRight: "8px",
    borderRadius: radius.round,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: cardColor.dangerEdge,
    backgroundColor: color.raised,
    fontFamily: font.body,
    fontSize: text.sm,
    color: color.danger,
  },
  errorBelowFilter: { top: "136px" },
  retry: {
    padding: 0,
    borderWidth: 0,
    backgroundColor: "transparent",
    fontFamily: font.body,
    fontSize: text.sm,
    color: color.accent,
    textDecoration: "underline",
    textUnderlineOffset: "3px",
    cursor: "pointer",
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "2px",
  },
});
