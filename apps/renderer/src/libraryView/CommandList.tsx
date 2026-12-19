import { bindingLabel, bindingsFor, isShortcutAction } from "@inkling/contracts/shortcuts";
import { Kbd } from "@inkling/ui";
import * as stylex from "@stylexjs/stylex";
import { useRouter, useRouterState } from "@tanstack/react-router";
import { useEffect, useRef } from "react";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import { platform } from "../desktop.ts";
import { useSpaces } from "../library/spaces.ts";
import { handledCommands } from "../shell/commands.ts";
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
    list.current?.querySelector(`#search-command-${active}`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  return (
    <div
      ref={list}
      id="search-commands"
      role="listbox"
      aria-label="Commands"
      // Keeps focus in the field, so typing still filters and Escape still returns.
      onMouseDown={(event) => event.preventDefault()}
      {...stylex.props(styles.list)}
    >
      {rows.length === 0 && <div {...stylex.props(styles.empty)}>No command matches</div>}
      {rows.map((row, index) => {
        const binding = isShortcutAction(row.action)
          ? bindingsFor(row.action.command, platform)[0]
          : undefined;
        return (
          // oxlint-disable-next-line jsx-a11y/click-events-have-key-events -- the field keeps focus and its ↑, ↓ and Enter drive the rows through aria-activedescendant.
          <div
            key={row.id}
            id={`search-command-${index}`}
            role="option"
            aria-selected={index === active}
            data-control={`command-${row.id}`}
            onMouseMove={() => index !== active && onActive(index)}
            onClick={() => onRun(row)}
            {...stylex.props(styles.row, index === active && styles.active)}
          >
            <span {...stylex.props(styles.label)}>{row.label}</span>
            {binding && <Kbd>{bindingLabel(binding, platform)}</Kbd>}
          </div>
        );
      })}
    </div>
  );
}

const styles = stylex.create({
  list: {
    position: "absolute",
    top: `calc(100% + ${space.s2})`,
    left: 0,
    right: 0,
    boxSizing: "border-box",
    maxHeight: "min(360px, calc(100vh - 120px))",
    overflowX: "hidden",
    overflowY: "auto",
    overscrollBehavior: "contain",
    scrollbarWidth: "thin",
    scrollbarColor: `${color.border} transparent`,
    padding: "5px",
    borderRadius: radius.tile,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.glassEdge,
    backgroundColor: color.glass,
    backdropFilter: "blur(20px) saturate(1.4)",
    boxShadow: `0 12px 32px ${color.shadow}`,
  },
  row: {
    display: "flex",
    alignItems: "center",
    gap: space.s3,
    height: "32px",
    paddingInline: space.s2,
    borderRadius: "8px",
    fontFamily: font.body,
    fontSize: text.md,
    color: color.inkSoft,
    cursor: "pointer",
    userSelect: "none",
  },
  active: { backgroundColor: color.overlayActive, color: color.inkStrong },
  label: {
    flexGrow: 1,
    minWidth: 0,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
  },
  empty: {
    paddingBlock: space.s2,
    paddingInline: space.s2,
    fontFamily: font.body,
    fontSize: text.md,
    color: color.muted,
  },
});
