import type { Space } from "@inkling/contracts";
import { bindingLabel, bindingsFor, isShortcutAction } from "@inkling/contracts/shortcuts";
import { Kbd } from "@inkling/ui";
import { ArchiveIcon, Icon } from "@inkling/ui/icons";
import * as stylex from "@stylexjs/stylex";
import { useRouter, useRouterState } from "@tanstack/react-router";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import { platform } from "../desktop.ts";
import { useSpaces } from "../library/spaces.ts";
import { useSpaceThumbs } from "../library/spaceThumbs.ts";
import { railSections } from "../settings/sections.ts";
import { handledCommands } from "../shell/commands.ts";
import { DotGrid } from "../shell/Sidebar.tsx";
import { SpaceCover } from "../shell/SpaceCover.tsx";
import {
  type CommandMode,
  type CommandRow,
  commandList,
  commandRows,
  rankRows,
} from "./commandMode.ts";

/** The rows command mode offers here, best match first; none outside command mode. */
export function useCommandRows(mode: CommandMode) {
  const router = useRouter();
  const path = useRouterState({ select: (state) => state.location.pathname });
  const spaces = useSpaces();
  if (!mode) return [];
  const { history } = router;
  const rows = commandRows({
    handled: handledCommands(),
    canGoBack: history.canGoBack(),
    canGoForward: history.location.state.__TSR_index < history.length - 1,
    path,
    spaces,
  });
  return rankRows(rows, mode.filter);
}

function SpaceIcon({ space }: { space: Space }) {
  return <SpaceCover space={space} thumbs={useSpaceThumbs(space)} style={styles.cover} />;
}

/** The mark the sidebar or the settings rail shows for the same place. */
function RowIcon({ row, spaces }: { row: CommandRow; spaces: readonly Space[] }) {
  const [kind, id] = row.id.split(/:(.*)/u);
  let icon: ReactNode = null;
  if (row.id === "go:everything") icon = <DotGrid />;
  else if (row.id === "go:archive") icon = <Icon icon={ArchiveIcon} size={16} />;
  else if (kind === "space") {
    const found = spaces.find((candidate) => candidate.id === id);
    if (found) icon = <SpaceIcon space={found} />;
  } else if (kind === "settings") {
    const section = railSections.find((candidate) => candidate.id === id);
    if (section) icon = <Icon icon={section.icon} size={16} />;
  }
  return icon && <span {...stylex.props(styles.icon)}>{icon}</span>;
}

const below = (element: HTMLElement) =>
  element.scrollTop + element.clientHeight < element.scrollHeight - 1;

/** The search field's command list: a static table filtered as you type, never a search. */
export function CommandList({
  rows,
  active,
  onActive,
  onRun,
}: {
  rows: readonly CommandRow[];
  active: number;
  onActive: (index: number) => void;
  onRun: (row: CommandRow) => void;
}) {
  const list = useRef<HTMLDivElement>(null);
  const spaces = useSpaces();
  // More rows below the fold: a fade at the bottom says so.
  const [more, setMore] = useState(false);

  useEffect(() => {
    commandList.set({
      rows,
      choose: (id) => {
        const row = rows.find((candidate) => candidate.id === id);
        if (row) onRun(row);
      },
    });
    return () => commandList.set(null);
  }, [rows, onRun]);

  useEffect(() => {
    const element = list.current;
    if (!element) return;
    element.querySelector(`#search-command-${active}`)?.scrollIntoView({ block: "nearest" });
    setMore(rows.length > 0 && below(element));
  }, [active, rows]);

  const groups = [...new Set(rows.map((row) => row.group))];
  return (
    <div
      ref={list}
      id="search-commands"
      role="listbox"
      aria-label="Commands"
      onScroll={(event) => setMore(below(event.currentTarget))}
      // Keeps focus in the field, so typing still filters and Escape still returns.
      onMouseDown={(event) => event.preventDefault()}
      {...stylex.props(styles.list)}
    >
      {rows.length === 0 && <div {...stylex.props(styles.empty)}>No command matches</div>}
      {groups.map((group) => (
        <div
          key={group}
          role="group"
          aria-labelledby={`search-commands-${group}`}
          {...stylex.props(styles.group)}
        >
          <div id={`search-commands-${group}`} {...stylex.props(styles.heading)}>
            {group}
          </div>
          {rows.map((row, index) => {
            if (row.group !== group) return null;
            const binding = isShortcutAction(row.action)
              ? bindingsFor(row.action.command, platform)[0]
              : undefined;
            const selected = index === active;
            return (
              // oxlint-disable-next-line jsx-a11y/click-events-have-key-events -- the field keeps focus and its ↑, ↓ and Enter drive the rows through aria-activedescendant.
              <div
                key={row.id}
                id={`search-command-${index}`}
                role="option"
                aria-selected={selected}
                aria-label={row.phrase}
                data-control={`command-${row.id}`}
                onMouseMove={() => !selected && onActive(index)}
                onClick={() => onRun(row)}
                {...stylex.props(styles.row, selected && styles.active)}
              >
                <RowIcon row={row} spaces={spaces} />
                <span {...stylex.props(styles.label)}>{row.label}</span>
                {binding && (
                  <Kbd style={[styles.keycap, selected && styles.keycapActive]}>
                    {bindingLabel(binding, platform)}
                  </Kbd>
                )}
              </div>
            );
          })}
        </div>
      ))}
      {more && <div aria-hidden="true" {...stylex.props(styles.fade)} />}
    </div>
  );
}

const fadeHeight = "36px";

const styles = stylex.create({
  list: {
    position: "absolute",
    top: `calc(100% + ${space.s2})`,
    left: 0,
    right: 0,
    boxSizing: "border-box",
    maxHeight: "min(380px, calc(100vh - 120px))",
    overflowX: "hidden",
    overflowY: "auto",
    overscrollBehavior: "contain",
    scrollbarWidth: "thin",
    scrollbarColor: `${color.borderStrong} transparent`,
    padding: space.s1,
    borderRadius: radius.tile,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.borderStrong,
    backgroundColor: color.surface,
    boxShadow: `0 16px 40px ${color.shadow}`,
  },
  group: { paddingBottom: space.s1 },
  heading: {
    paddingTop: space.s2,
    paddingBottom: space.s1,
    paddingInline: space.s2,
    fontFamily: font.body,
    fontSize: text.xs,
    lineHeight: "14px",
    fontWeight: 500,
    color: color.muted,
    userSelect: "none",
  },
  row: {
    display: "flex",
    alignItems: "center",
    gap: space.s3,
    height: "35px",
    paddingInline: space.s2,
    borderRadius: radius.control,
    fontFamily: font.body,
    fontSize: text.md,
    color: color.inkSoft,
    cursor: "pointer",
    userSelect: "none",
  },
  active: { backgroundColor: color.overlayActive, color: color.inkStrong },
  icon: {
    display: "grid",
    placeItems: "center",
    width: "18px",
    height: "18px",
    flexShrink: 0,
    color: color.muted,
  },
  cover: { width: "18px", height: "18px", borderRadius: "5px" },
  label: {
    flexGrow: 1,
    minWidth: 0,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
  },
  keycap: { borderColor: color.borderStrong, color: color.inkSoft },
  keycapActive: { color: color.inkStrong },
  empty: {
    paddingBlock: space.s2,
    paddingInline: space.s2,
    fontFamily: font.body,
    fontSize: text.md,
    color: color.muted,
  },
  // Sticks to the bottom of the scrolled view, over the rows that continue under it.
  fade: {
    position: "sticky",
    bottom: `calc(-1 * ${space.s1})`,
    height: fadeHeight,
    marginTop: `calc(-1 * ${fadeHeight})`,
    marginInline: `calc(-1 * ${space.s1})`,
    backgroundImage: `linear-gradient(to bottom, transparent, ${color.surface})`,
    pointerEvents: "none",
  },
});
