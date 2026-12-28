import { Icon, SettingsIcon, ShuffleIcon, SidebarIcon, TrashIcon } from "inkling-ui/icons";
import { useQuery } from "@tanstack/react-query";
import { Link, useNavigate, useSearch as useRouteSearch } from "@tanstack/react-router";
import { type KeyboardEvent, type ReactNode, useLayoutEffect, useRef } from "react";
import * as stylex from "@stylexjs/stylex";
import { cardColor, color, font, motion, radius, text } from "inkling-ui/tokens.stylex";
import { useCaptureState } from "../capture/capture.ts";
import { chrome } from "../desktop.ts";
import { assetUrl } from "../library/assets.ts";
import { shownScope, useActiveTotal, useScopeThumbs } from "../library/cards.ts";
import { activeScope } from "../library/scope.ts";
import { search, useSearch } from "../library/search.ts";
import { useSelector } from "@tanstack/react-store";
import { setSidebarOpen } from "../libraryView/viewState.ts";
import { Mascot } from "../mascot/Mascot.tsx";
import { useMascotMood } from "../mascot/useMascotMood.ts";
import { libraryQuery } from "../queryClient.ts";
import { useAppearance } from "../settings/appearance.ts";
import { endShuffle, useShuffling } from "../shuffle/session.ts";
import { AddMenu } from "./AddMenu.tsx";
import { IndexingRing } from "./IndexingRing.tsx";
import { NavButton, NavLink } from "./NavRow.tsx";
import { railRow } from "./railRow.stylex.ts";
import { compactSidebarWidth, sidebarExpanded } from "./sidebarGeometry.ts";
import { SpacesSection } from "./SpacesSection.tsx";
import { UpdateRow } from "./UpdateRow.tsx";
import { useSelectionGlide } from "./useSelectionGlide.ts";
import { useLayoutGlide } from "./useReorderGlide.ts";
import { railRows, styles } from "./sidebarStyles.ts";

// Keep the shipped nine-dot Everything glyph unchanged.
export function DotGrid() {
  return (
    <svg width="17" height="17" viewBox="0 0 24 24" aria-hidden="true">
      {[5, 12, 19].flatMap((cy) =>
        [5, 12, 19].map((cx) => (
          <circle key={`${cx}-${cy}`} cx={cx} cy={cy} r="2.2" fill="currentColor" />
        )),
      )}
    </svg>
  );
}

const useSearchIndexing = () =>
  useQuery(
    libraryQuery(
      ["searchIndexing"],
      async (client) => (await client.status({})).searchIndexing,
      (change) => change._tag === "SearchIndexReady",
    ),
  ).data === true;

function SidebarMascot() {
  const query = useSearch((state) => state.query);
  const captureFailed = useCaptureState((state) => state.error !== null);
  // The mascot stays as the compact rail's way back, even during search.
  const mood = useMascotMood({ searchFocused: false, query, captureFailed });
  return <Mascot mood={mood} size={40} visible />;
}

function steppedRow(event: KeyboardEvent<HTMLElement>) {
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return undefined;
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return undefined;
  const row = event.target;
  return row instanceof HTMLElement && row.matches("[data-sidebar-nav]") ? row : undefined;
}

/** Strip's Everything: the library's newest pictures over its name and count. */
function StripEverything({ active, count }: { active: boolean; count: ReactNode }) {
  const thumbs = useScopeThumbs(activeScope, 4);
  const urls = thumbs ? thumbs.split("\n").flatMap((path) => assetUrl(path) ?? []) : [];
  return (
    // oxlint-disable-next-line inkling/named-control -- the logo opens a route, which the `navigate` command reaches at /.
    <Link
      to="/"
      draggable={false}
      onClick={() => search.clear()}
      aria-current={active ? "page" : undefined}
      data-sidebar-nav
      {...stylex.props(styles.hero, active && styles.heroActive)}
    >
      {urls.length > 0 && (
        <span aria-hidden="true" data-sidebar-label {...stylex.props(styles.strip)}>
          {urls.map((url) => (
            <img
              key={url}
              src={url}
              alt=""
              draggable={false}
              decoding="async"
              {...stylex.props(styles.stripImage)}
            />
          ))}
        </span>
      )}
      <span {...stylex.props(styles.heroText)}>
        <span data-sidebar-label>Everything</span>
        <span data-sidebar-label {...stylex.props(styles.heroCount)}>
          {typeof count === "number" ? count.toLocaleString() : count}
        </span>
      </span>
    </Link>
  );
}

export function Sidebar({
  open,
  visualOpen,
  narrow,
}: {
  open: boolean;
  visualOpen: boolean;
  narrow: boolean;
}) {
  const total = useActiveTotal();
  const shown = useSelector(shownScope, (scope) => scope._tag);
  const shuffling = useShuffling();
  const navigate = useNavigate();
  const settingsOpen = useRouteSearch({
    from: "__root__",
    select: (search) => search.settings !== undefined,
  });

  const compact = !visualOpen;
  // Closing lays rows and the footer out for the rail at once, so they travel with the edge.
  const rail = compact || !open;
  // The compact rail is one design; Strip is a look of the expanded sidebar.
  const strip = useAppearance().sidebar === "strip" && !rail;
  const area = useLayoutGlide<HTMLElement>(`${rail} ${strip}`, narrow ? 0 : 300);
  const track = useSelectionGlide();
  const openSettings = () =>
    void navigate({ to: ".", search: (prev) => ({ ...prev, settings: "general" }) });
  const compactWidth = compactSidebarWidth(chrome.controls);
  const width = visualOpen ? sidebarExpanded : compactWidth;
  const reopenButton = useRef<HTMLButtonElement>(null);
  const returnToggleFocus = useRef(false);
  const toggle = () => {
    returnToggleFocus.current = true;
    setSidebarOpen(!open);
  };
  useLayoutEffect(() => {
    if (!returnToggleFocus.current || visualOpen !== open) return;
    returnToggleFocus.current = false;
    // The rail's mascot is no keyboard stop, so closing hands focus to the open row instead.
    const rows = area.current?.querySelectorAll<HTMLElement>("[data-sidebar-nav]") ?? [];
    const target = open
      ? reopenButton.current
      : ([...rows].find((row) => row.getAttribute("aria-current") === "page") ?? rows[0]);
    target?.focus({ preventScroll: true });
  }, [open, visualOpen, area]);
  // Up and Down step through the destinations; Tab still visits each row's own buttons.
  const stepFocus = (event: KeyboardEvent<HTMLElement>) => {
    const row = steppedRow(event);
    if (!row) return;
    const rows = [...event.currentTarget.querySelectorAll<HTMLElement>("[data-sidebar-nav]")];
    const next = rows[rows.indexOf(row) + (event.key === "ArrowDown" ? 1 : -1)];
    event.preventDefault();
    next?.focus();
  };
  // A held arrow only moves focus and the row opens on release, so a Smart Space runs its search once.
  const openStepped = (event: KeyboardEvent<HTMLElement>) => {
    const row = steppedRow(event);
    if (row && !row.hasAttribute("aria-current")) row.click();
  };
  const indexing = useSearchIndexing();
  const indexingRing = <IndexingRing label="Updating search for this version" />;
  return (
    <>
      {narrow && open && (
        // oxlint-disable-next-line inkling/named-control -- the `toggleSidebar` command opens and closes the sidebar.
        <button
          type="button"
          aria-label="Close navigation"
          onClick={() => setSidebarOpen(false)}
          {...stylex.props(styles.scrim)}
        />
      )}
      {/* oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- key events bubble from the rows; the aside itself is never a keyboard target. */}
      <aside
        ref={area}
        id="library-navigation"
        aria-label="Library"
        data-collapsed={compact}
        onKeyDown={stepFocus}
        onKeyUp={openStepped}
        {...stylex.props(
          styles.sidebar,
          styles.width(width),
          rail && railRows,
          rail && styles.railSidebar,
          rail && chrome.controls === "native-left" && styles.railNativeLeft,
          narrow && open && styles.narrow,
          chrome.controls === "native-left" && styles.belowLights,
        )}
      >
        <div data-tauri-drag-region="" {...stylex.props(styles.brand, rail && styles.brandRail)}>
          {compact ? (
            // oxlint-disable-next-line inkling/named-control -- the `toggleSidebar` command opens and closes the sidebar.
            <button
              type="button"
              ref={reopenButton}
              // The mascot is a pointer shortcut; the keyboard reopens with the sidebar shortcut.
              tabIndex={-1}
              aria-label="Open sidebar"
              title="Open sidebar"
              data-glide="mascot"
              data-bench="sidebar-toggle"
              aria-expanded={false}
              aria-controls="library-navigation"
              onClick={toggle}
              {...stylex.props(styles.mascotButton)}
            >
              <SidebarMascot />
            </button>
          ) : (
            <span data-glide="mascot" {...stylex.props(styles.mascotButton)}>
              <SidebarMascot />
            </span>
          )}
          {!compact && (
            <>
              <span data-sidebar-label {...stylex.props(styles.wordmark)}>
                inkling
              </span>
              {!rail && <AddMenu compact={false} />}
              {/* oxlint-disable-next-line inkling/named-control -- the `toggleSidebar` command opens and closes the sidebar. */}
              <button
                type="button"
                ref={reopenButton}
                aria-label="Close sidebar"
                title="Close sidebar"
                data-sidebar-label
                data-bench="sidebar-toggle"
                aria-expanded={open}
                aria-controls="library-navigation"
                onClick={toggle}
                {...stylex.props(styles.close)}
              >
                <Icon icon={SidebarIcon} size={16} />
              </button>
            </>
          )}
        </div>
        {/* Closing, Add glides from the top bar to its spot under the mascot. */}
        {rail && (
          <div {...stylex.props(styles.railAdd)}>
            <AddMenu compact />
          </div>
        )}
        <div
          ref={track}
          {...stylex.props(styles.track, rail && styles.railTrack, strip && styles.stripTrack)}
        >
          <nav
            aria-label="Main navigation"
            {...stylex.props(styles.rows, rail && styles.railRowsGap)}
          >
            {strip ? (
              <StripEverything
                active={shown === "Active" && !shuffling}
                count={indexing ? indexingRing : total}
              />
            ) : (
              // oxlint-disable-next-line inkling/named-control -- Everything opens a route, which the `navigate` command reaches at /.
              <NavLink
                to="/"
                glide="everything"
                compact={compact}
                rail={rail}
                active={shown === "Active" && !shuffling}
                slides
                icon={compact && indexing ? indexingRing : <DotGrid />}
                label="Everything"
                count={indexing ? indexingRing : total}
                onClick={() => search.clear()}
              />
            )}
            {/* oxlint-disable-next-line inkling/named-control -- Shuffle opens a route, which the `shuffle` command and `navigate` to /shuffle reach. */}
            <NavLink
              to="/shuffle"
              glide="shuffle"
              compact={compact}
              rail={rail}
              active={shuffling}
              slides
              icon={<Icon icon={ShuffleIcon} size={compact ? 18 : 16} />}
              label="Shuffle"
              // Each visit from here is a new session.
              onClick={endShuffle}
            />
          </nav>
          <SpacesSection compact={compact} rail={rail} strip={strip} />
        </div>
        <div {...stylex.props(styles.footer, rail && styles.railFooter)}>
          <UpdateRow compact={compact} />
          {/* oxlint-disable-next-line inkling/named-control -- Trash opens a route, which the `navigate` command reaches at /trash. */}
          <NavLink
            to="/trash"
            tone="footer"
            glide="archive"
            compact={compact}
            rail={rail}
            active={shown === "Archived"}
            icon={<Icon icon={TrashIcon} size={compact ? 18 : 16} />}
            label="Trash"
            onClick={() => search.clear()}
          />
          <div data-glide="settings">
            <NavButton
              control="settings"
              tone="footer"
              active={settingsOpen}
              expanded={settingsOpen}
              controls="settings-sheet"
              compact={compact}
              icon={<Icon icon={SettingsIcon} size={compact ? 18 : 16} />}
              label="Settings"
              onClick={openSettings}
            />
          </div>
        </div>
      </aside>
    </>
  );
}

// The rail's rows are 38px tall, so each tile control sits evenly in the rail.
