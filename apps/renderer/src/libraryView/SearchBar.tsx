import { ChevronDownIcon, ChevronUpIcon, Icon, SearchIcon } from "inkling-ui/icons";
import { Glass, Kbd } from "inkling-ui";
import * as stylex from "@stylexjs/stylex";
import { useNavigate, useRouter } from "@tanstack/react-router";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { color, font, motion, radius, space, text } from "inkling-ui/tokens.stylex";
import { chrome } from "../desktop.ts";
import { search, useSearch } from "../library/search.ts";
import { MascotEyes } from "../mascot/Mascot.tsx";
import { handleCommand } from "../shell/commands.ts";
import { runAction } from "../shell/useCommands.ts";
import { CommandList, useCommandRows } from "./CommandList.tsx";
import {
  type CommandMode,
  type CommandRow,
  fieldInput,
  fieldValue,
  leaving,
  moveActive,
} from "./commandMode.ts";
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
 * At rest a pill naming what the grid shows; focused, the full search field.
 * Only the glass backing morphs between the two measured bounds; text and
 * pointer targets stay unscaled. Search always runs over the whole library.
 */
export function SearchBar({ viewName, inLibrary }: { viewName: string; inLibrary: boolean }) {
  const navigate = useNavigate();
  const router = useRouter();
  const query = useSearch((state) => state.query);
  // Typed `>` first: the field lists commands instead of searching.
  const [mode, setMode] = useState<CommandMode>(null);
  const rows = useCommandRows(mode);
  const active = mode && rows.length > 0 ? Math.min(mode.active, rows.length - 1) : -1;
  const focused = useViewState((state) => state.searchFocused);
  const input = useRef<HTMLInputElement>(null);
  const surface = useRef<HTMLDivElement>(null);
  const origin = useRef<DOMRect | null>(null);
  const flight = useRef<Animation | null>(null);
  const focusChanged = (next: boolean) => {
    if (focused === next) return;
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

  const runRow = (row: CommandRow) => {
    setMode(null);
    if (row.clearsSearch) search.clear();
    input.current?.blur();
    void runAction(router, row.action);
  };

  const captionPill = chrome.controls === "custom-right";
  return (
    <div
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
            <span {...stylex.props(styles.restName)}>{viewName}</span>
          </span>
        )}
        {focused && (
          <span {...stylex.props(styles.eyes)}>
            <MascotEyes size={22} bobbing={query !== ""} />
          </span>
        )}
        {mode && (
          <span aria-hidden="true" {...stylex.props(styles.mark)}>
            &gt;
          </span>
        )}
        <input
          ref={input}
          type="search"
          value={fieldValue(mode, query)}
          placeholder={mode ? "Type a command…" : captionPill ? "Search" : "Search your library"}
          aria-label="Search your library"
          aria-controls={mode ? "search-commands" : undefined}
          aria-activedescendant={active >= 0 ? `search-command-${active}` : undefined}
          spellCheck={false}
          autoComplete="off"
          onFocus={() => focusChanged(true)}
          onBlur={() => {
            setMode(null);
            focusChanged(false);
          }}
          onChange={(event) => {
            const next = fieldInput(mode, event.target.value);
            setMode(next.mode);
            if (next.query === null) return;
            search.setQuery(next.query);
            if (next.query.trim() && !inLibrary) void navigate({ to: "/" });
          }}
          onKeyDown={(event) => {
            if (mode) {
              const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
              const field = event.currentTarget;
              const atStart = field.selectionStart === 0 && field.selectionEnd === 0;
              if (step) setMode(moveActive(mode, step, rows.length));
              else if (event.key === "Enter" && rows[active]) runRow(rows[active]);
              else if (event.key === "Backspace" && atStart) setMode(null);
              else if (event.key === "Escape") {
                setMode(null);
                if (leaving(query) === "close") field.blur();
              } else return;
              event.preventDefault();
              return;
            }
            if (event.key === "Enter") void search.submit();
            if (event.key !== "Escape") return;
            event.preventDefault();
            search.clear();
            event.currentTarget.blur();
          }}
          {...stylex.props(styles.input, focused ? styles.inputEnter : styles.hidden)}
        />
        {focused && (
          <span {...stylex.props(styles.hint)}>
            {mode && (
              <>
                <Kbd style={styles.key}>
                  <Icon icon={ChevronUpIcon} size={10} strokeWidth={2} />
                  <Icon icon={ChevronDownIcon} size={10} strokeWidth={2} />
                </Kbd>
                <Kbd style={styles.key}>Enter</Kbd>
              </>
            )}
            {!mode && query === "" && (
              <>
                <Kbd style={styles.key}>&gt;</Kbd>
                <span {...stylex.props(styles.hintWords)}>commands</span>
              </>
            )}
            <Kbd style={styles.key}>esc</Kbd>
            {mode && leaving(query) === "search" ? "to search" : "to close"}
          </span>
        )}
      </label>
      {mode && (
        <CommandList
          rows={rows}
          active={active}
          onActive={(index) => setMode({ ...mode, active: index })}
          onRun={runRow}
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
    columnGap: "8px",
    width: "100%",
    paddingLeft: "13px",
    paddingRight: "16px",
    cursor: "pointer",
    whiteSpace: "nowrap",
  },
  labelExpanded: {
    columnGap: "12px",
    paddingInline: "16px",
    cursor: "text",
  },
  rest: {
    display: "inline-flex",
    alignItems: "center",
    columnGap: "7px",
    minWidth: 0,
    fontFamily: font.body,
    fontSize: text.md,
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
  restIcon: { display: "grid", flexShrink: 0, color: color.muted },
  restName: { minWidth: 0, overflow: "hidden", textOverflow: "ellipsis" },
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
  // Commands only after a `>` at the start of the field, shown as this mark.
  mark: {
    display: "grid",
    placeItems: "center",
    flexShrink: 0,
    height: "20px",
    paddingInline: "6px",
    // Tighter than the label's gap, so the mark reads as part of the query.
    marginInlineEnd: `calc(-1 * ${space.s1})`,
    borderRadius: "5px",
    backgroundColor: color.accentSoft,
    color: color.accentStrong,
    fontFamily: font.mono,
    fontSize: text.md,
  },
  hint: {
    alignItems: "center",
    columnGap: "6px",
    fontFamily: font.body,
    fontSize: text.xs,
    lineHeight: "14px",
    whiteSpace: "nowrap",
    color: color.muted,
    display: { default: "flex", "@media (max-width: 780px)": "none" },
    animationName: towardEdge,
    animationDuration: motion.layout,
    animationTimingFunction: motion.enter,
    animationDelay: { default: "130ms", [reduced]: "0s" },
    animationFillMode: "backwards",
  },
  hintWords: { marginInlineEnd: space.s1 },
  key: { height: "18px", minWidth: "18px", fontSize: "10px", columnGap: "1px" },
});
