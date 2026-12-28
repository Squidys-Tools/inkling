import { Icon, MoreHorizontalIcon } from "inkling-ui/icons";
import type { Space, SpaceColor } from "inkling-library-core";
import * as stylex from "@stylexjs/stylex";
import { Link, useNavigate } from "@tanstack/react-router";
import { type PointerEvent, useRef, useState } from "react";
import { cardColor, color, font, motion, radius, text } from "inkling-ui/tokens.stylex";
import { search } from "../library/search.ts";
import { useSpaceThumbs } from "../library/spaceThumbs.ts";
import { deleteSpace, moveSpace, recolorSpace, renameSpace } from "../library/spaces.ts";
import { spaceRowMarker } from "../markers.stylex.ts";
import { endShuffle } from "../shuffle/session.ts";
import { CompactSpaceRow } from "./CompactSpaceRow.tsx";
import { railRow } from "./railRow.stylex.ts";
import { confirm } from "./confirm.ts";
import { setSidebarOpen } from "../libraryView/viewState.ts";
import { SelectionFill } from "./NavRow.tsx";
import { dragSteps } from "./sidebarGeometry.ts";
import { SpaceCover, SpaceStrip } from "./SpaceCover.tsx";
import { glide } from "./useReorderGlide.ts";
import { opensMenu, openSpaceMenu } from "./spaceMenu.ts";
import { kindName } from "../library/spaceNames.ts";

async function confirmDelete(space: Space) {
  // A Regular Space's filing is the user's own work, so emptying it asks first.
  if (space.kind !== "regular" || !space.itemCount) return true;
  return confirm({
    message: `Delete the ${kindName(space.kind)} “${space.name}”?`,
    detail: `Its ${space.itemCount} ${space.itemCount === 1 ? "item stays" : "items stay"} in your library.`,
    confirmLabel: `Delete ${kindName(space.kind)}`,
    destructive: true,
  });
}

export function SpaceRow({
  space,
  selected,
  count,
  compact,
  rail,
  strip,
  index,
  lastIndex,
  dropTarget,
}: {
  space: Space;
  selected: boolean;
  count: number | undefined;
  compact: boolean;
  /** Laid out for the rail: while the sidebar closes, and once it is closed. */
  rail: boolean;
  /** The Strip look: the name over the four newest pictures. Otherwise the newest is the cover. */
  strip: boolean;
  index: number;
  lastIndex: number;
  /** Cards dragged from the grid are over it, and a drop files them here. */
  dropTarget: boolean;
}) {
  const navigate = useNavigate();
  const [renaming, setRenaming] = useState<string | null>(null);
  const [lift, setLift] = useState<number | null>(null);
  const dragged = useRef(false);
  const refocus = useRef(false);
  // The field fires blur as it unmounts, so only the first of Enter, Escape or blur settles it.
  const editing = useRef(false);
  const caretAtEnd = useRef(false);
  const thumbs = useSpaceThumbs(space);

  const commit = async (draft: string) => {
    setRenaming(null);
    // A failed rename reopens the field with what was typed, so nothing is lost.
    if (await renameSpace(space, draft)) return;
    editing.current = true;
    setRenaming(draft);
  };
  const startRename = (atEnd: boolean) => {
    if (compact) setSidebarOpen(true);
    editing.current = true;
    caretAtEnd.current = atEnd;
    setRenaming(space.name);
  };
  const finishRename = (save: boolean) => {
    if (!editing.current || renaming === null) return;
    editing.current = false;
    if (save) void commit(renaming);
    else setRenaming(null);
  };

  const remove = async () => {
    if (!(await confirmDelete(space))) return;
    if ((await deleteSpace(space)) && selected) void navigate({ to: "/" });
  };
  const can = { up: index > 0, down: index < lastIndex };
  const actions = {
    shuffle: () => {
      endShuffle();
      void navigate({ to: "/shuffle", search: { space: space.id } });
    },
    up: () => void moveSpace(space, -1),
    down: () => void moveSpace(space, 1),
    color: (choice: SpaceColor) => void recolorSpace(space, choice),
    rename: () => startRename(false),
    delete: () => void remove(),
  };
  if (compact && renaming === null)
    return (
      <CompactSpaceRow
        space={space}
        selected={selected}
        thumbs={thumbs}
        can={can}
        actions={actions}
        dropTarget={dropTarget}
      />
    );

  const startDrag = (event: PointerEvent<HTMLDivElement>) => {
    dragged.current = false;
    if (event.button !== 0 || renaming !== null || lastIndex === 0) return;
    if (event.target instanceof Element && event.target.closest("button")) return;
    const row = event.currentTarget;
    const gap = row.parentElement ? parseFloat(getComputedStyle(row.parentElement).rowGap) : 0;
    const pitch = row.offsetHeight + (gap || 0);
    const startY = event.clientY;
    let steps = 0;
    let held = 0;
    // Listen on the window: reordering moves this row's node, which would drop a pointer capture.
    const listening = new AbortController();
    const signal = listening.signal;
    const end = () => {
      listening.abort();
      setLift(null);
      delete row.dataset.lifted;
      // The dropped row settles into its slot instead of jumping there.
      if (dragged.current) glide(row, held);
      // After this release's click: one that lands outside the row would leave the flag set.
      setTimeout(() => (dragged.current = false));
    };
    window.addEventListener(
      "pointermove",
      (move) => {
        const offset = move.clientY - startY;
        if (!dragged.current && Math.abs(offset) < 5) return;
        dragged.current = true;
        // On the node, not in state: a swap's store update renders before setLift does,
        // and that render's reorder glide must already skip the row under the pointer.
        row.dataset.lifted = "";
        const wanted = dragSteps(offset, pitch, index, lastIndex);
        // Each crossed row is one swap, shown at once, so the list reorders under the pointer.
        for (; steps < wanted; steps++) void moveSpace(space, 1);
        for (; steps > wanted; steps--) void moveSpace(space, -1);
        held =
          Math.max(-index * pitch, Math.min((lastIndex - index) * pitch, offset)) - steps * pitch;
        setLift(held);
      },
      { signal },
    );
    window.addEventListener("pointerup", end, { signal });
    window.addEventListener("pointercancel", end, { signal });
    window.addEventListener("blur", end, { signal });
  };

  return (
    // Dragging is a pointer shortcut; the row's menu holds Move up and Move down for the keyboard.
    <div
      onPointerDown={startDrag}
      onClickCapture={(event) => {
        // The release that ends a drag must not open the Space it was dropped on.
        if (!dragged.current) return;
        dragged.current = false;
        event.preventDefault();
        event.stopPropagation();
      }}
      onContextMenu={(event) => {
        if (renaming === null) void openSpaceMenu(event, space, can, actions);
      }}
      data-space-id={space.id}
      data-glide={`space ${space.id}`}
      {...stylex.props(
        styles.row,
        strip ? styles.stripRow : styles.coverRow,
        selected && (strip ? styles.stripSelected : styles.selected),
        renaming !== null && styles.renaming,
        lift !== null && styles.lifted,
        lift !== null && styles.lift(lift),
        dropTarget && styles.dropTarget,
        spaceRowMarker,
      )}
    >
      {selected && !strip && <SelectionFill rail={rail && !compact} />}
      {!strip && (
        <SpaceCover
          space={space}
          thumbs={thumbs}
          glide={`cover ${space.id}`}
          style={[styles.cover, rail && styles.railCover]}
        />
      )}
      {renaming !== null ? (
        <input
          // oxlint-disable-next-line jsx-a11y/no-autofocus -- The field appears because the user asked to rename; typing goes straight into it.
          autoFocus
          value={renaming}
          aria-label={`Rename ${space.name}`}
          maxLength={80}
          onChange={(event) => setRenaming(event.target.value)}
          onFocus={(event) => {
            const field = event.currentTarget;
            // A double-click edits where the name is; Rename from the menu replaces it.
            if (caretAtEnd.current) field.setSelectionRange(field.value.length, field.value.length);
            else field.select();
          }}
          onKeyDown={(event) => {
            event.stopPropagation();
            if (event.key !== "Enter" && event.key !== "Escape") return;
            // The field goes away under the keyboard, so focus returns to the row it renamed.
            refocus.current = true;
            finishRename(event.key === "Enter");
          }}
          // Blur keeps what was typed, like renaming in a file manager.
          onBlur={() => finishRename(true)}
          {...stylex.props(styles.rename, strip && styles.stripRename)}
        />
      ) : (
        // oxlint-disable-next-line inkling/named-control -- the row opens a route, which the `navigate` command reaches at /space/<id>.
        <Link
          to="/space/$id"
          params={{ id: space.id }}
          ref={(link) => {
            if (!link || !refocus.current) return;
            refocus.current = false;
            link.focus({ preventScroll: true });
          }}
          // A native link drag would cancel the pointer events that reorder the row.
          draggable={false}
          onClick={() => search.clear()}
          onDoubleClick={(event) => {
            event.preventDefault();
            startRename(true);
          }}
          onKeyDown={(event) => {
            if (opensMenu(event)) void openSpaceMenu(event, space, can, actions);
          }}
          aria-current={selected ? "page" : undefined}
          data-sidebar-nav
          {...stylex.props(styles.name, strip && styles.stripName)}
        >
          <span data-sidebar-label {...stylex.props(styles.nameText)}>
            {space.name}
          </span>
          <span data-sidebar-label {...stylex.props(styles.count)}>
            {count?.toLocaleString()}
          </span>
        </Link>
      )}
      {strip && (
        // Outside the link, so renaming keeps the row's height and pictures.
        <span aria-hidden="true" data-sidebar-label {...stylex.props(styles.strip)}>
          <SpaceStrip space={space} thumbs={thumbs} />
        </span>
      )}
      {renaming === null && (
        // oxlint-disable-next-line inkling/named-control -- the `openMenu` command opens a Space's menu by name.
        <button
          type="button"
          aria-label={`Actions for ${space.name}`}
          title="Rename, color, move, delete"
          aria-haspopup="menu"
          onClick={(event) => void openSpaceMenu(event, space, can, actions)}
          {...stylex.props(styles.more, strip && styles.stripMore)}
        >
          <Icon icon={MoreHorizontalIcon} size={16} />
        </button>
      )}
    </div>
  );
}

const styles = stylex.create({
  row: {
    position: "relative",
    display: "flex",
    alignItems: "center",
    height: "32px",
    minWidth: 0,
    borderRadius: radius.control,
    backgroundColor: { default: "transparent", ":hover": color.overlayActive },
    fontSize: "14px",
    color: { default: color.inkSoft, ":hover": color.inkStrong },
    userSelect: "none",
    transitionProperty: "color, background-color, box-shadow",
    transitionDuration: motion.micro,
  },
  coverRow: { height: railRow.height },
  dropTarget: {
    backgroundColor: { default: cardColor.dropWash, ":hover": cardColor.dropWash },
    boxShadow: `inset 0 0 0 1px ${color.accent}`,
    color: { default: color.inkStrong, ":hover": color.inkStrong },
  },
  selected: {
    isolation: "isolate",
    fontWeight: 600,
    backgroundColor: { default: "transparent", ":hover": "transparent" },
    color: { default: color.inkStrong, ":hover": color.inkStrong },
  },
  stripRow: { height: "70px", borderRadius: radius.tile },
  stripSelected: {
    fontWeight: 600,
    backgroundColor: { default: color.hover, ":hover": color.hover },
    boxShadow: `inset 0 0 0 1px ${color.borderStrong}`,
    color: { default: color.inkStrong, ":hover": color.inkStrong },
  },
  // The link still covers the whole row, pictures included, so any click opens the Space.
  // The strip carries the Space's mark, so the name starts at the strip's edge.
  stripName: {
    alignItems: "flex-start",
    paddingTop: "7px",
    paddingLeft: "12px",
    borderRadius: radius.tile,
  },
  stripRename: { alignSelf: "flex-start", marginTop: "7px", marginLeft: "12px" },
  strip: {
    position: "absolute",
    left: "8px",
    right: "8px",
    bottom: "8px",
    height: "32px",
    pointerEvents: "none",
  },
  // Under the link, which covers the whole row, so a click on the picture opens the Space.
  cover: { position: "absolute", left: "8px", top: "6px" },
  // The rail row's cover and its center, so the swap to that row at the end of closing moves
  // nothing. The open row takes this cover size as soon as it starts closing.
  railCover: { left: "7px", top: "6px", width: "26px", height: "26px" },
  lifted: {
    zIndex: 1,
    backgroundColor: { default: color.hover, ":hover": color.hover },
    boxShadow: `0 6px 18px ${color.shadow}`,
    cursor: "grabbing",
  },
  lift: (offset: number) => ({ transform: `translateY(${offset}px)` }),
  name: {
    display: "flex",
    alignItems: "center",
    columnGap: "10px",
    flexGrow: 1,
    minWidth: 0,
    height: "100%",
    // The link is the whole row, so a click anywhere opens the Space and focus lights the row.
    paddingLeft: "40px",
    paddingRight: "10px",
    color: "inherit",
    textDecoration: "none",
    backgroundColor: { default: "transparent", ":focus-visible": color.overlayActive },
    outline: "none",
    borderRadius: radius.control,
  },
  nameText: {
    flexGrow: 1,
    minWidth: 0,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
  },
  count: {
    width: "40px",
    flexShrink: 0,
    textAlign: "right",
    fontFamily: font.mono,
    fontSize: text.sm,
    lineHeight: "16px",
    fontWeight: 400,
    fontVariantNumeric: "tabular-nums",
    color: color.muted,
    opacity: {
      default: 1,
      [stylex.when.ancestor(":hover", spaceRowMarker)]: 0,
      [stylex.when.ancestor(":has(:focus-visible)", spaceRowMarker)]: 0,
    },
  },
  // Over the count, shown on hover or keyboard focus, so revealing it lays nothing out.
  // Keyboard focus only: a clicked Space keeps focus, and its count must stay readable.
  more: {
    position: "absolute",
    right: "7px",
    top: "7px",
    display: "grid",
    placeItems: "center",
    width: "22px",
    height: "22px",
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
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    opacity: {
      default: 0,
      [stylex.when.ancestor(":hover", spaceRowMarker)]: 1,
      [stylex.when.ancestor(":has(:focus-visible)", spaceRowMarker)]: 1,
    },
    transitionProperty: "opacity, color, background-color",
    transitionDuration: motion.micro,
  },
  // Centered on the name's line, which sits at the top of a Strip row.
  stripMore: { top: "4px" },
  renaming: {
    backgroundColor: { default: color.overlayActive, ":hover": color.overlayActive },
    boxShadow: `inset 0 0 0 1px ${color.borderStrong}`,
  },
  // The name's own spot, font and weight, so editing it moves nothing.
  rename: {
    flexGrow: 1,
    minWidth: 0,
    marginLeft: "40px",
    marginRight: "10px",
    appearance: "none",
    padding: 0,
    borderWidth: 0,
    backgroundColor: "transparent",
    color: color.inkStrong,
    caretColor: color.accent,
    fontFamily: "inherit",
    fontSize: "inherit",
    fontWeight: "inherit",
    lineHeight: "normal",
    outline: "none",
  },
});
