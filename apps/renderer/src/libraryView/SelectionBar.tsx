import type { CardScope } from "@inkling/contracts";
import { Button, Glass, IconButton } from "@inkling/ui";
import {
  BookmarkIcon,
  Icon,
  LinkIcon,
  MinusIcon,
  TrashIcon,
  UndoIcon,
  XIcon,
} from "@inkling/ui/icons";
import * as stylex from "@stylexjs/stylex";
import { useSelector } from "@tanstack/react-store";
import { useState } from "react";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import { copyLinks, linksOf, setManyArchived, setManyInSpace } from "../cards/cardActions.ts";
import { useSpaces } from "../library/spaces.ts";
import { showContextMenu } from "../menu/contextMenu.tsx";
import { clearSelection, inOrder, selection } from "./selection.ts";

/**
 * Floats over the grid while cards are picked: how many, and what can be done to all of them at
 * once. Move to Trash applies at once and offers Undo, as trashing one card does.
 */
export function SelectionBar({ order, scope }: { order: readonly string[]; scope: CardScope }) {
  const picked = useSelector(selection, (state) => inOrder(state, order), {
    compare: (a, b) => a.length === b.length && a.every((id, index) => id === b[index]),
  });
  const spaces = useSpaces();
  const [choosing, setChoosing] = useState(false);
  if (picked.length === 0) return null;

  const archive = scope._tag === "Archived";
  const regular = archive ? [] : spaces.filter((space) => space.kind === "regular");
  const here = scope._tag === "Space" ? spaces.find((space) => space.id === scope.spaceId) : null;
  const links = linksOf(picked).length;
  // Says how many links it copies when only some of the picked items have one.
  const copyLabel =
    links < picked.length && links > 0
      ? `Copy ${links} ${links === 1 ? "link" : "links"}`
      : picked.length === 1
        ? "Copy link"
        : "Copy links";

  const chooseSpace = async (button: HTMLElement) => {
    const rect = button.getBoundingClientRect();
    setChoosing(true);
    const chosen = await showContextMenu(
      regular.map((space) => ({ type: "item", id: `add:${space.id}`, label: space.name })),
      { x: rect.left, y: rect.top },
      "Add to Space",
      // The bar is glass already: an opaque menu keeps the screen to three blurred layers.
      { above: true, opaque: true },
    );
    setChoosing(false);
    if (chosen) await setManyInSpace(chosen.slice("add:".length), picked, true);
  };

  return (
    <div {...stylex.props(styles.dock)}>
      <Glass role="toolbar" aria-label="Selected items" style={styles.bar}>
        <span role="status" {...stylex.props(styles.count)}>
          {picked.length.toLocaleString()} selected
        </span>
        <span aria-hidden="true" {...stylex.props(styles.rule)} />
        {regular.length > 0 && (
          <Button
            data-control="selection-add-to-space"
            aria-haspopup="menu"
            aria-expanded={choosing}
            style={choosing && styles.open}
            icon={<Icon icon={BookmarkIcon} size={14} />}
            onClick={(event) => void chooseSpace(event.currentTarget)}
          >
            Add to Space
          </Button>
        )}
        {here && (
          <Button
            data-control="selection-remove-from-space"
            title={`Remove from ${here.name}`}
            icon={<Icon icon={MinusIcon} size={14} />}
            onClick={() => void setManyInSpace(here.id, picked, false)}
          >
            Remove from Space
          </Button>
        )}
        {archive ? (
          <Button
            data-control="selection-restore"
            icon={<Icon icon={UndoIcon} size={14} />}
            onClick={() => void setManyArchived(picked, false)}
          >
            Restore
          </Button>
        ) : (
          <Button
            data-control="selection-archive"
            icon={<Icon icon={TrashIcon} size={14} />}
            onClick={() => void setManyArchived(picked, true)}
          >
            Move to Trash
          </Button>
        )}
        <Button
          data-control="selection-copy-links"
          disabled={links === 0}
          title={links === 0 ? "None of these has a link" : undefined}
          icon={<Icon icon={LinkIcon} size={14} />}
          onClick={() => copyLinks(picked)}
        >
          {copyLabel}
        </Button>
        <span aria-hidden="true" {...stylex.props(styles.rule, styles.tightRule)} />
        <IconButton
          data-control="selection-clear"
          label="Clear selection (Esc)"
          icon={<Icon icon={XIcon} size={14} />}
          onClick={clearSelection}
        />
      </Glass>
    </div>
  );
}

const styles = stylex.create({
  // Above the grid's bottom fade, centered on the cards rather than the window.
  dock: {
    position: "absolute",
    left: "14px",
    right: "14px",
    bottom: "20px",
    zIndex: 3,
    display: "flex",
    justifyContent: "center",
    pointerEvents: "none",
  },
  bar: {
    display: "flex",
    alignItems: "center",
    gap: space.s1,
    maxWidth: "100%",
    paddingBlock: space.s1,
    paddingLeft: space.s4,
    paddingRight: space.s1,
    borderRadius: radius.round,
    pointerEvents: "auto",
  },
  count: {
    flexShrink: 0,
    fontFamily: font.body,
    fontSize: text.md,
    fontWeight: 600,
    color: color.inkStrong,
    whiteSpace: "nowrap",
    fontVariantNumeric: "tabular-nums",
  },
  rule: {
    flexShrink: 0,
    width: "1px",
    height: "18px",
    marginInline: space.s2,
    backgroundColor: color.borderStrong,
  },
  tightRule: { marginInline: space.s1 },
  open: { backgroundColor: color.overlayActive, color: color.inkStrong },
});
