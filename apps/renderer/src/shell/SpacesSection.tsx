import { Icon, PlusIcon, SearchIcon, XIcon } from "inkling-ui/icons";
import { Button, srOnly } from "inkling-ui";
import * as stylex from "@stylexjs/stylex";
import { useNavigate } from "@tanstack/react-router";
import {
  type DragEvent,
  type KeyboardEvent,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { setManyInSpace } from "../cards/cardActions.ts";
import { carriedItems } from "../cards/itemDrag.ts";
import { cardColor, color, font, motion, radius, text } from "inkling-ui/tokens.stylex";
import { shownScope, useScope, useScopeThumbs } from "../library/cards.ts";
import { search } from "../library/search.ts";
import { rememberSpaceCount, useSpaceCounts } from "../library/spaceCounts.ts";
import { rememberSpaceThumbs } from "../library/spaceThumbs.ts";
import { createSpace, dismissSpaceError, useSpaceError, useSpaces } from "../library/spaces.ts";
import { useSelector } from "@tanstack/react-store";
import { useShuffling } from "../shuffle/session.ts";
import { SpaceRow } from "./SpaceRow.tsx";
import { useReorderGlide } from "./useReorderGlide.ts";
import { kindName } from "../library/spaceNames.ts";
import type { Space, SpaceKind } from "inkling-library-core";
import {
  closeSpaceDraft,
  createDraftedSpace,
  openSpaceDraft,
  updateSpaceDraft,
  useSpaceDraft,
} from "./spaceDraft.ts";

/** Each end of the list fades only while rows hide past it, reaching full depth 24px in. */
function fadeEdges(node: HTMLElement) {
  // Measured from the rows' layout, not scrollHeight: the sidebar's glide moves rows with transforms,
  // which scrollHeight counts, and nothing re-measures once they land.
  const rows = node.querySelectorAll<HTMLElement>(":scope > *");
  const first = rows[0];
  const last = rows[rows.length - 1];
  const content = first && last ? last.offsetTop + last.offsetHeight - first.offsetTop : 0;
  const below = content - node.clientHeight - node.scrollTop;
  setFade(node, "--fade-top", Math.min(Math.max(node.scrollTop, 0), 24));
  setFade(node, "--fade-bottom", Math.min(Math.max(below, 0), 24));
}

// An unchanged value is not written again: each write restyles the list.
function setFade(node: HTMLElement, name: string, depth: number) {
  const value = `${depth}px`;
  if (node.style.getPropertyValue(name) !== value) node.style.setProperty(name, value);
}

export function SpacesSection({
  compact = false,
  rail = compact,
  strip = false,
}: {
  compact?: boolean;
  /** Laid out for the rail: while the sidebar closes, and once it is closed. */
  rail?: boolean;
  strip?: boolean;
}) {
  const spaces = useSpaces();
  const shown = useSelector(shownScope);
  const shownState = useScope(shown);
  const draft = useSpaceDraft();
  const error = useSpaceError();
  const remembered = useSpaceCounts();
  const shownSpace = shown._tag === "Space" ? shown.spaceId : null;
  // Shuffle's own row is the selected one while it runs, over whatever the grid shows.
  const shuffling = useShuffling();
  const shownTotal = shownState?.status === "ready" ? shownState.total : undefined;
  const shownSmart = spaces.some((space) => space.id === shownSpace && space.kind === "smart");
  useEffect(() => {
    if (shownSpace !== null && shownSmart && shownTotal !== undefined)
      rememberSpaceCount(shownSpace, shownTotal);
  }, [shownSpace, shownSmart, shownTotal]);
  const shownThumbs = useScopeThumbs(shown, 4);
  const shownReady = shownState?.status === "ready";
  const list = useReorderGlide(spaces.map((space) => space.id).join(" "));
  // The Regular Space a drag of cards from the grid is over: a drop files them there.
  const [dropTarget, setDropTarget] = useState<string | null>(null);
  const targetOf = (event: DragEvent<HTMLElement>) => {
    const row = event.target instanceof Element ? event.target.closest("[data-space-id]") : null;
    const id = row instanceof HTMLElement ? row.dataset.spaceId : undefined;
    const regular = spaces.some((space) => space.id === id && space.kind === "regular");
    return regular && carriedItems() ? (id ?? null) : null;
  };
  // Rows added, removed or restyled change what is hidden without a scroll or a resize of the
  // list, so each row is watched too. Measured once layout is done, not during the render:
  // reading it there forces a layout every time the sidebar renders.
  const fades = useRef<{ observer: ResizeObserver; watched: WeakSet<Element> } | null>(null);
  useLayoutEffect(() => {
    const node = list.current;
    if (!node) return;
    const observer = new ResizeObserver((entries) => {
      for (const { target } of entries) if (!target.isConnected) observer.unobserve(target);
      fadeEdges(node);
    });
    observer.observe(node);
    fades.current = { observer, watched: new WeakSet() };
    return () => {
      observer.disconnect();
      fades.current = null;
    };
  }, [list]);
  useLayoutEffect(() => {
    const node = list.current;
    if (!node || !fades.current) return;
    const { observer, watched } = fades.current;
    for (const row of node.children) {
      if (watched.has(row)) continue;
      watched.add(row);
      observer.observe(row);
    }
  });
  useEffect(() => {
    if (shownSpace !== null && shownReady)
      rememberSpaceThumbs(shownSpace, shownThumbs ? shownThumbs.split("\n") : []);
  }, [shownSpace, shownReady, shownThumbs]);

  // Piles are filed by hand and Trails fill themselves, so each kind keeps its own group.
  const piles = spaces.filter((space) => space.kind === "regular");
  const trails = spaces.filter((space) => space.kind === "smart");
  const rows = (group: readonly Space[]) =>
    group.map((space, index) => {
      const selected = shownSpace === space.id;
      // A Trail has no stored membership: its count is read when it opens and kept after.
      const count = space.itemCount ?? (selected ? shownTotal : undefined) ?? remembered[space.id];
      return (
        <SpaceRow
          key={space.id}
          space={space}
          selected={selected && !shuffling}
          count={count}
          compact={compact}
          rail={rail}
          strip={strip}
          index={index}
          lastIndex={group.length - 1}
          dropTarget={dropTarget === space.id}
        />
      );
    });
  const heading = (kind: SpaceKind) => {
    const name = kindName(kind);
    const open = draft.open && draft.kind === kind;
    return (
      <>
        <span data-sidebar-label data-glide={kind === "smart" ? "trails-label" : "spaces-label"}>
          {`${name}s`}
        </span>
        <button
          data-control={kind === "smart" ? "add-trail" : "add-space"}
          type="button"
          aria-label={`Add a ${name}`}
          title={`Add a ${name}`}
          aria-expanded={open}
          data-sidebar-label
          data-glide={kind === "smart" ? "trail-add" : "space-add"}
          onClick={() => (open ? closeSpaceDraft() : openSpaceDraft("", kind))}
          {...stylex.props(styles.add)}
        >
          <Icon icon={PlusIcon} size={14} />
        </button>
      </>
    );
  };

  return (
    <div {...stylex.props(styles.section)}>
      {/* The rail has no headings or +; closing fades them out with the labels. */}
      <div {...stylex.props(styles.header, rail && styles.railHeader)}>
        {!compact && heading("regular")}
      </div>
      <div
        ref={list}
        data-glide-hold="spaces"
        onScroll={(event) => fadeEdges(event.currentTarget)}
        onDragOver={(event) => {
          const target = targetOf(event);
          if (target !== dropTarget) setDropTarget(target);
          if (!target) return;
          // Taken here, so the window's own drop handling leaves it alone.
          event.preventDefault();
          event.dataTransfer.dropEffect = "copy";
        }}
        onDragLeave={(event) => {
          const box = event.currentTarget.getBoundingClientRect();
          const { clientX: x, clientY: y } = event;
          if (x <= box.left || x >= box.right || y <= box.top || y >= box.bottom)
            setDropTarget(null);
        }}
        onDrop={(event) => {
          const target = targetOf(event);
          const carried = carriedItems();
          setDropTarget(null);
          if (!target || !carried) return;
          event.preventDefault();
          void setManyInSpace(target, carried, true);
        }}
        {...stylex.props(styles.list, rail && styles.railList)}
      >
        {rows(piles)}
        {compact ? (
          piles.length > 0 &&
          trails.length > 0 && <div aria-hidden {...stylex.props(styles.railDivider)} />
        ) : (
          <div {...stylex.props(styles.header, styles.groupHeader, rail && styles.railHeader)}>
            {heading("smart")}
          </div>
        )}
        {rows(trails)}
      </div>
      {draft.open && !compact && <SpaceDraftForm />}
      {error && (
        <div {...stylex.props(styles.error)}>
          <p role="alert" {...stylex.props(styles.errorText)}>
            {error}
          </p>
          <button
            data-control="dismiss-space-error"
            type="button"
            aria-label="Dismiss this error"
            onClick={dismissSpaceError}
            {...stylex.props(styles.dismiss)}
          >
            <Icon icon={XIcon} size={14} />
          </button>
        </div>
      )}
    </div>
  );
}

function SpaceDraftForm() {
  const navigate = useNavigate();
  const draft = useSpaceDraft();
  const hint = useId();
  const query = draft.query.trim();
  const smart = draft.kind === "smart";
  const closeOnEscape = (event: KeyboardEvent) => {
    if (event.key === "Escape") closeSpaceDraft();
  };

  return (
    <form
      {...stylex.props(styles.form)}
      onSubmit={async (event) => {
        event.preventDefault();
        const created = await createDraftedSpace(createSpace);
        if (!created) return;
        search.clear();
        void navigate({ to: "/space/$id", params: { id: created.id } });
      }}
    >
      <input
        // oxlint-disable-next-line jsx-a11y/no-autofocus -- The form opens because the user asked for a new Space; its name is the next thing typed.
        autoFocus
        value={draft.name}
        onChange={(event) => updateSpaceDraft({ name: event.target.value })}
        onKeyDown={closeOnEscape}
        placeholder={
          smart && query ? `Save “${query}” as…` : `Name this ${smart ? "Trail" : "Pile"}`
        }
        aria-label={`${smart ? "Trail" : "Pile"} name`}
        maxLength={80}
        {...stylex.props(styles.input)}
      />
      {/* Native radios: arrow keys, one tab stop and group semantics come from the platform. */}
      <fieldset data-control="space-kind" {...stylex.props(styles.kinds)}>
        <legend {...stylex.props(srOnly)}>Pile or Trail</legend>
        {(["regular", "smart"] as const).map((kind) => (
          <label
            key={kind}
            {...stylex.props(styles.kind, draft.kind === kind && styles.kindSelected)}
          >
            <input
              type="radio"
              name="space-kind"
              value={kind}
              checked={draft.kind === kind}
              aria-describedby={hint}
              onChange={() => updateSpaceDraft({ kind })}
              {...stylex.props(srOnly, stylex.defaultMarker())}
            />
            {kindName(kind)}
          </label>
        ))}
      </fieldset>
      {/* The search stays in the draft while it is Regular, so switching back brings it back. */}
      {smart && (
        <label {...stylex.props(styles.input, styles.searchField)}>
          <Icon icon={SearchIcon} size={13} />
          <input
            data-control="space-draft-search"
            value={draft.query}
            onChange={(event) => updateSpaceDraft({ query: event.target.value })}
            onKeyDown={closeOnEscape}
            placeholder="Search to save"
            aria-label="Search this Trail follows"
            spellCheck={false}
            maxLength={512}
            {...stylex.props(styles.searchInput)}
          />
        </label>
      )}
      <p id={hint} {...stylex.props(styles.hint)}>
        {!smart
          ? query
            ? `Starts empty; “${query}” won’t be saved.`
            : "Holds only what you add. Right-click a card and choose Add to Pile."
          : query
            ? "Fills itself with everything that matches this search, now and later."
            : "With no search, it shows everything you have saved."}
      </p>
      <div {...stylex.props(styles.actions)}>
        <Button data-control="cancel-space" onClick={closeSpaceDraft}>
          Cancel
        </Button>
        <Button variant="primary" type="submit" disabled={!draft.name.trim()}>
          {`Create ${kindName(draft.kind)}`}
        </Button>
      </div>
    </form>
  );
}

const enter = stylex.keyframes({
  from: { opacity: 0, transform: "translateY(-6px)" },
  to: { opacity: 1, transform: "none" },
});

const styles = stylex.create({
  section: { display: "flex", flexDirection: "column", rowGap: "2px", minHeight: 0 },
  header: {
    position: "relative",
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    height: "28px",
    paddingLeft: "11px",
    paddingRight: "10px",
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: "16px",
    fontWeight: 500,
    letterSpacing: "0.02em",
    color: color.muted,
  },
  railHeader: { height: 0 },
  // Sits in the scrolling list, so the Trails start below the last Pile.
  groupHeader: { marginTop: "10px" },
  railDivider: {
    height: "1px",
    marginBlock: "4px",
    marginInline: "12px",
    backgroundColor: color.border,
  },
  add: {
    display: "grid",
    placeItems: "center",
    width: "22px",
    height: "22px",
    marginRight: "-3px",
    appearance: "none",
    padding: 0,
    borderWidth: 0,
    borderRadius: "6px",
    backgroundColor: {
      default: "transparent",
      ":hover": color.overlayActive,
      ":active": color.hover,
    },
    color: { default: color.muted, ":hover": color.inkStrong },
    cursor: "pointer",
    transitionProperty: "color, background-color",
    transitionDuration: motion.micro,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
  },
  list: {
    display: "grid",
    gridTemplateColumns: "minmax(0, 1fr)",
    rowGap: "2px",
    minHeight: 0,
    overflowY: "auto",
    scrollbarWidth: "none",
    // The mask reads only alpha, so any opaque color would do.
    maskImage: `linear-gradient(to bottom, transparent, ${color.window} var(--fade-top, 0px), ${color.window} calc(100% - var(--fade-bottom, 0px)), transparent)`,
  },
  railList: { rowGap: "6px" },
  form: {
    display: "grid",
    rowGap: "8px",
    paddingTop: "6px",
    paddingInline: "10px",
    paddingBottom: "10px",
    animationName: enter,
    animationDuration: motion.mascot,
    animationTimingFunction: motion.enter,
  },
  input: {
    boxSizing: "border-box",
    width: "100%",
    minHeight: "33px",
    paddingInline: "10px",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: { default: color.border, ":focus": color.accent },
    borderRadius: "8px",
    backgroundColor: color.surface,
    color: color.ink,
    fontFamily: font.body,
    fontSize: text.md,
    outline: "none",
    "::placeholder": { color: color.faint },
  },
  searchField: {
    display: "flex",
    alignItems: "center",
    columnGap: "7px",
    color: color.muted,
    cursor: "text",
    borderColor: { default: color.border, ":focus-within": color.accent },
  },
  searchInput: {
    flexGrow: 1,
    minWidth: 0,
    padding: 0,
    borderWidth: 0,
    backgroundColor: "transparent",
    color: color.ink,
    fontFamily: font.body,
    fontSize: text.md,
    outline: "none",
    "::placeholder": { color: color.faint },
  },
  kinds: {
    display: "grid",
    gridTemplateColumns: "1fr 1fr",
    columnGap: "3px",
    minWidth: 0,
    margin: 0,
    padding: "3px",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    borderRadius: radius.control,
    backgroundColor: color.surface,
  },
  kind: {
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    paddingBlock: "6px",
    borderRadius: "6px",
    fontSize: text.sm,
    color: { default: color.muted, ":hover": color.ink },
    cursor: "pointer",
    // The real input is clipped, so the label draws its focus ring.
    outline: {
      default: "none",
      [stylex.when.descendant(":focus-visible")]: `2px solid ${color.accent}`,
    },
    outlineOffset: "3px",
  },
  kindSelected: {
    backgroundColor: color.accentSoft,
    fontWeight: 600,
    color: { default: color.accent, ":hover": color.accent },
  },
  hint: { margin: 0, fontSize: text.xs, lineHeight: 1.45, color: color.muted },
  actions: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    columnGap: "10px",
  },
  error: {
    display: "flex",
    alignItems: "flex-start",
    columnGap: "8px",
    marginTop: "8px",
    paddingBlock: "8px",
    paddingLeft: "9px",
    paddingRight: "7px",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: cardColor.dangerEdge,
    borderRadius: "8px",
    backgroundColor: cardColor.dangerWash,
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: 1.4,
    color: color.danger,
  },
  errorText: { flexGrow: 1, margin: 0 },
  dismiss: {
    display: "grid",
    placeItems: "center",
    minWidth: "24px",
    minHeight: "24px",
    appearance: "none",
    padding: "2px",
    borderWidth: 0,
    borderRadius: "5px",
    backgroundColor: { default: "transparent", ":hover": color.dangerSoft },
    color: { default: color.danger, ":hover": color.ink },
    cursor: "pointer",
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
  },
});
