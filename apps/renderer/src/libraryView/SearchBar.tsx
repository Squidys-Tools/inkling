import { Icon, SearchIcon, XIcon } from "@inkling/ui/icons";
import {
  chipSearchQuery,
  joinSearchChips,
  parseSearchQuery,
  removeSearchChip,
  reopenLastChip,
  searchChips,
} from "@inkling/ingestion/search-query";
import { Glass } from "@inkling/ui";
import * as stylex from "@stylexjs/stylex";
import { useNavigate } from "@tanstack/react-router";
import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { color, font, motion, radius } from "@inkling/ui/tokens.stylex";
import { chrome } from "../desktop.ts";
import { search, useSearch } from "../library/search.ts";
import { MascotEyes } from "../mascot/Mascot.tsx";
import { handleCommand } from "../shell/commands.ts";
import { BrowsePanel } from "./BrowsePanel.tsx";
import { filterLabel, kindDots } from "./searchFilters.ts";
import { setSearchFocused, useViewState } from "./viewState.ts";
import { searchSurfaceFrames } from "./searchSurface.ts";

// The glass grows outward from the centred pill, so its content travels outward
// with it: eyes and query from the right, the hint from the left.
const fromCentre = stylex.keyframes({
  from: { opacity: 0, transform: "translateX(28px) scale(0.9)" },
  to: { opacity: 1, transform: "none" },
});
const fromCentreSoft = stylex.keyframes({
  from: { opacity: 0, transform: "translateX(16px)" },
  to: { opacity: 1, transform: "none" },
});
const towardEdge = stylex.keyframes({
  from: { opacity: 0, transform: "translateX(-16px)" },
  to: { opacity: 1, transform: "none" },
});
const settle = stylex.keyframes({
  from: { opacity: 0, transform: "scale(0.94)" },
  to: { opacity: 1, transform: "none" },
});
const reduced = "@media (prefers-reduced-motion: reduce)";

/**
 * At rest a pill naming what the grid shows; focused, the full search field. Only the
 * glass backing morphs between the measured bounds. A Space scope and complete filter
 * tokens show as chips before the input, which edits the rest of the query.
 */
export function SearchBar({
  viewName,
  inLibrary,
  scopeName,
}: {
  viewName: string;
  /** The route shows a grid search fills: Everything or a Space. Elsewhere typing goes to Everything. */
  inLibrary: boolean;
  /** The Space search runs inside, or null. */
  scopeName: string | null;
}) {
  const navigate = useNavigate();
  const inputId = useId();
  const query = useSearch((state) => state.query);
  const { chips, text } = searchChips(query);
  const focused = useViewState((state) => state.searchFocused);
  // Picking a browse chip puts the panel away so the results show; it returns on the
  // next focus, or once the query is empty again.
  const [browsing, setBrowsing] = useState(true);
  if (!browsing && !query) setBrowsing(true);
  const input = useRef<HTMLInputElement>(null);
  const surface = useRef<HTMLDivElement>(null);
  const origin = useRef<DOMRect | null>(null);
  const flight = useRef<Animation | null>(null);
  const focusChanged = (next: boolean) => {
    if (focused === next) return;
    if (next) setBrowsing(true);
    // Read the current animated bounds before changing layout, including a mid-flight reversal.
    origin.current = surface.current?.getBoundingClientRect() ?? null;
    setSearchFocused(next);
  };

  useLayoutEffect(() => {
    const element = surface.current;
    const from = origin.current;
    origin.current = null;
    flight.current?.cancel();
    if (!element || !from || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const computed = getComputedStyle(element);
    const frames = searchSurfaceFrames(
      from,
      element.getBoundingClientRect(),
      computed.borderRadius,
    );
    if (!frames) return;
    const duration = parseFloat(computed.transitionDuration) * 1000;
    const animation = element.animate(frames, {
      duration: duration * (focused ? 1 : 0.7),
      easing: computed.transitionTimingFunction,
    });
    flight.current = animation;
    return () => animation.cancel();
  }, [focused]);

  useEffect(() => {
    const stop = () => flight.current?.cancel();
    window.addEventListener("resize", stop);
    return () => window.removeEventListener("resize", stop);
  }, []);

  useEffect(
    () =>
      handleCommand("search", () => {
        // A page covering the library makes this field inert; search goes back to the library first.
        if (!input.current?.closest("[inert]")) return input.current?.focus();
        void navigate({ to: "/" }).then(() => requestAnimationFrame(() => input.current?.focus()));
      }),
    [navigate],
  );

  const changeQuery = (value: string) => {
    search.setQuery(value);
    if (value.trim() && !inLibrary) void navigate({ to: "/" });
  };
  // A discrete change (a chip added or removed) searches now, with no pause to wait out.
  const applyQuery = (value: string) => {
    changeQuery(value);
    void search.submit();
    input.current?.focus();
  };
  // Everything is the library route; the scope follows the view, so leaving the Space widens it.
  const widen = () => void navigate({ to: "/" }).then(() => input.current?.focus());

  const captionPill = chrome.controls === "custom-right";
  return (
    <div
      // The field and its browse chips are one control: focus moving between them keeps it open.
      onFocus={() => focusChanged(true)}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) focusChanged(false);
      }}
      {...stylex.props(
        styles.field,
        focused ? styles.expanded : styles.resting,
        captionPill && styles.captionCorridor,
        captionPill && focused && styles.captionExpanded,
        captionPill && !focused && styles.captionResting,
      )}
    >
      <Glass ref={surface} aria-hidden="true" data-bench="search-surface" style={styles.surface} />
      <label
        htmlFor={inputId}
        {...stylex.props(
          styles.label,
          focused && styles.labelExpanded,
          captionPill && styles.captionLabel,
        )}
      >
        {!focused && (
          <span {...stylex.props(styles.rest)} aria-hidden="true">
            <span {...stylex.props(styles.restIcon)}>
              <Icon icon={SearchIcon} size={14} />
            </span>
            {viewName}
          </span>
        )}
        {focused && (
          <span {...stylex.props(styles.eyes)}>
            <MascotEyes size={22} bobbing={query !== ""} />
          </span>
        )}
        {focused && (scopeName || chips.length > 0) && (
          <span {...stylex.props(styles.chips)}>
            {scopeName && (
              <span {...stylex.props(styles.chip, styles.scope)}>
                <span {...stylex.props(styles.chipLabel)}>in {scopeName}</span>
                <button
                  type="button"
                  aria-label="Search Everything"
                  title="Search Everything"
                  data-control="search-scope"
                  onClick={widen}
                  {...stylex.props(styles.chipClear)}
                >
                  <Icon icon={XIcon} size={14} />
                </button>
              </span>
            )}
            {chips.map(({ token, filter }) => (
              <span key={token} {...stylex.props(styles.chip)}>
                {filter.field === "kind" && (
                  <span {...stylex.props(styles.dot, kindDots[filter.kind])} />
                )}
                <span {...stylex.props(styles.chipLabel)}>{filterLabel(filter)}</span>
                <button
                  type="button"
                  aria-label={`Remove ${token}`}
                  title={`Remove ${token}`}
                  data-control={`clear-filter-${token}`}
                  onClick={() => applyQuery(removeSearchChip(query, token))}
                  {...stylex.props(styles.chipClear)}
                >
                  <Icon icon={XIcon} size={14} />
                </button>
              </span>
            ))}
          </span>
        )}
        <input
          ref={input}
          id={inputId}
          type="search"
          value={text}
          placeholder={chips.length ? "" : captionPill ? "Search" : "Search your mind"}
          aria-label="Search your mind"
          spellCheck={false}
          autoComplete="off"
          // A token turns into a chip once a space completes it.
          onChange={(event) =>
            changeQuery(
              chipSearchQuery(
                joinSearchChips(
                  chips.map((chip) => chip.token),
                  event.target.value,
                ),
              ),
            )
          }
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              const completed = chipSearchQuery(`${query} `);
              if (searchChips(completed).chips.length > chips.length) changeQuery(completed);
              void search.submit();
            }
            const field = event.currentTarget;
            if (event.key === "Backspace" && !field.value) {
              // The last chip comes back as text to edit; the scope chip goes last.
              const reopened = reopenLastChip(query);
              if (reopened !== null) {
                event.preventDefault();
                changeQuery(reopened);
                return;
              }
              if (scopeName) {
                event.preventDefault();
                widen();
                return;
              }
            }
            if (event.key !== "Escape") return;
            event.preventDefault();
            search.clear();
            field.blur();
          }}
          {...stylex.props(styles.input, focused ? styles.inputEnter : styles.hidden)}
        />
        {focused && <kbd {...stylex.props(styles.hint)}>esc to close</kbd>}
      </label>
      {focused && browsing && !parseSearchQuery(query).text && (
        <BrowsePanel
          query={query}
          onEscape={(chip) => {
            search.clear();
            chip.blur();
          }}
          onQuery={(next) => {
            setBrowsing(false);
            applyQuery(next);
          }}
        />
      )}
    </div>
  );
}

const styles = stylex.create({
  // The inset caption pill keeps its slot while hidden, so a small window must
  // leave it room rather than letting the centered search field pass beneath it.
  captionCorridor: {
    left: { default: "50%", "@media (max-width: 1023px)": "calc((100% - 129px) / 2)" },
    maxWidth: { default: "none", "@media (max-width: 1023px)": "calc(100% - 129px)" },
  },
  captionExpanded: {
    width: {
      default: "min(700px, calc(100% - 304px))",
      "@media (max-width: 1023px)": "calc(100% - 129px)",
    },
    minWidth: {
      default: "min(420px, calc(100% - 28px))",
      "@media (max-width: 1023px)": "0px",
    },
  },
  // Follows the caption pill's 13px inset, so the resting field stays level with it.
  captionResting: { top: "14px" },
  captionLabel: {
    boxSizing: { default: "content-box", "@media (max-width: 1023px)": "border-box" },
    minWidth: { default: "auto", "@media (max-width: 1023px)": "0px" },
  },
  field: {
    position: "absolute",
    left: "50%",
    zIndex: 3,
    display: "flex",
    color: color.muted,
    transform: "translateX(-50%)",
    pointerEvents: "auto",
    WebkitAppRegion: "no-drag",
  },
  surface: {
    position: "absolute",
    inset: 0,
    borderRadius: "inherit",
    pointerEvents: "none",
    transformOrigin: "top left",
    transitionProperty: "none",
    transitionDuration: motion.layout,
    transitionTimingFunction: motion.enter,
  },
  resting: {
    top: "9px",
    height: "34px",
    borderRadius: "17px",
  },
  expanded: {
    top: "1px",
    height: "50px",
    width: "min(700px, calc(100% - 304px))",
    minWidth: "min(420px, calc(100% - 28px))",
    borderRadius: radius.card,
  },
  label: {
    position: "relative",
    display: "flex",
    alignItems: "center",
    gap: "8px",
    width: "100%",
    paddingLeft: "13px",
    paddingRight: "16px",
    cursor: "pointer",
    whiteSpace: "nowrap",
  },
  labelExpanded: {
    gap: "12px",
    paddingInline: "16px",
    cursor: "text",
  },
  rest: {
    display: "inline-flex",
    alignItems: "center",
    gap: "8px",
    fontFamily: font.body,
    fontSize: "13px",
    lineHeight: "16px",
    fontWeight: 600,
    color: color.ink,
    // Waits for the closing glass to reach the pill before the name lands in it.
    animationName: settle,
    animationDuration: motion.reveal,
    animationTimingFunction: motion.enter,
    animationDelay: { default: "90ms", [reduced]: "0s" },
    animationFillMode: "backwards",
  },
  restIcon: { display: "grid", opacity: 0.55 },
  // The scope chip and filter chips share one surface, so the field has one filter model.
  chip: {
    display: "inline-flex",
    alignItems: "center",
    flexShrink: 0,
    gap: "6px",
    minWidth: 0,
    height: "26px",
    paddingLeft: "10px",
    paddingRight: "1px",
    borderRadius: radius.round,
    backgroundColor: color.overlayActive,
    fontFamily: font.body,
    fontSize: "13px",
    lineHeight: "16px",
    color: color.ink,
    whiteSpace: "nowrap",
    animationName: fromCentreSoft,
    animationDuration: motion.layout,
    animationTimingFunction: motion.enter,
    animationDelay: { default: "90ms", [reduced]: "0s" },
    animationFillMode: "backwards",
  },
  // Chips keep their width up to most of the field; past that the scope's name gives way first.
  chips: { display: "flex", alignItems: "center", flexShrink: 0, gap: "6px", maxWidth: "70%" },
  scope: { flexShrink: 1, minWidth: 0, maxWidth: "320px", color: color.inkSoft },
  chipLabel: { minWidth: 0, overflow: "hidden", textOverflow: "ellipsis" },
  dot: { width: "6px", height: "6px", borderRadius: radius.round, flexShrink: 0 },
  chipClear: {
    display: "grid",
    flexShrink: 0,
    placeItems: "center",
    width: "24px",
    height: "24px",
    padding: 0,
    borderWidth: 0,
    borderRadius: radius.round,
    backgroundColor: { default: "transparent", ":hover": color.overlayHover },
    color: { default: color.muted, ":hover": color.inkStrong },
    cursor: "pointer",
    transitionProperty: "color, background-color",
    transitionDuration: motion.micro,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
  },
  eyes: {
    display: "flex",
    alignItems: "center",
    width: "24px",
    flexShrink: 0,
    animationName: fromCentre,
    animationDuration: motion.layout,
    animationTimingFunction: motion.enter,
    // Each delay keeps its element behind the glass edge that is travelling out to it.
    animationDelay: { default: "60ms", [reduced]: "0s" },
    animationFillMode: "backwards",
  },
  input: {
    flexGrow: 1,
    minWidth: 0,
    padding: 0,
    borderWidth: 0,
    backgroundColor: "transparent",
    color: color.ink,
    fontFamily: font.body,
    fontSize: "14px",
    outline: "none",
    "::placeholder": { color: color.muted },
    "::-webkit-search-cancel-button": { display: "none" },
  },
  inputEnter: {
    animationName: fromCentreSoft,
    animationDuration: motion.layout,
    animationTimingFunction: motion.enter,
    animationDelay: { default: "90ms", [reduced]: "0s" },
    animationFillMode: "backwards",
  },
  // Kept focusable at rest, so Tab and the shortcut still reach it.
  hidden: {
    position: "absolute",
    width: "1px",
    opacity: 0,
    pointerEvents: "none",
  },
  hint: {
    fontFamily: font.mono,
    fontSize: "10px",
    lineHeight: "12px",
    whiteSpace: "nowrap",
    color: color.muted,
    display: { default: "inline", "@media (max-width: 780px)": "none" },
    animationName: towardEdge,
    animationDuration: motion.layout,
    animationTimingFunction: motion.enter,
    animationDelay: { default: "130ms", [reduced]: "0s" },
    animationFillMode: "backwards",
  },
});
