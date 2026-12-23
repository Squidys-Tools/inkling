import { Icon, TrashIcon, UndoIcon } from "@inkling/ui/icons";
import * as stylex from "@stylexjs/stylex";
import { cardColor, color, font, motion, radius, text } from "@inkling/ui/tokens.stylex";
import type { CardView } from "../library/cardModel.ts";
import { use } from "react";
import { cardMarker } from "../markers.stylex.ts";
import { deleteForever, setArchived } from "./cardActions.ts";
import { CardTabIndex } from "./cardKeys.ts";

/** When a card in the Trash was put there, with Restore and Delete, shown on hover or focus. */
export function ArchivedControls({ view }: { view: CardView }) {
  const tabIndex = use(CardTabIndex);
  return (
    <div {...stylex.props(styles.layer)}>
      {/* One opaque bar along the bottom edge on every kind, so it never mixes with the card's own text. */}
      <div {...stylex.props(styles.actions)}>
        {view.archivedLabel && <span {...stylex.props(styles.when)}>{view.archivedLabel}</span>}
        <button
          data-control={`restore-${view.id}`}
          type="button"
          tabIndex={tabIndex}
          title="Restore to library"
          onClick={() => void setArchived(view.id, false)}
          {...stylex.props(styles.restore)}
        >
          <Icon icon={UndoIcon} size={12} />
          Restore
        </button>
        <button
          data-control={`delete-${view.id}`}
          type="button"
          tabIndex={tabIndex}
          aria-label={`Delete ${view.title}`}
          title="Delete permanently"
          onClick={() => void deleteForever(view)}
          {...stylex.props(styles.delete)}
        >
          <Icon icon={TrashIcon} size={13} />
        </button>
      </div>
    </div>
  );
}

const styles = stylex.create({
  // Over the card, and lifted with it. The cell's bottom 12px is the gap below the card.
  layer: {
    position: "absolute",
    top: 0,
    left: 0,
    right: 0,
    bottom: "12px",
    zIndex: 4,
    pointerEvents: "none",
    opacity: {
      default: 0,
      [stylex.when.ancestor(":hover", cardMarker)]: 1,
      [stylex.when.ancestor(":focus-within", cardMarker)]: 1,
    },
    transform: {
      default: "none",
      [stylex.when.ancestor(":hover", cardMarker)]: "translateY(-2px)",
    },
    transitionProperty: "opacity, transform",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.standard,
  },
  when: {
    minWidth: 0,
    marginRight: "auto",
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    paddingInline: "8px",
    color: color.ink,
    fontFamily: font.mono,
    fontSize: text.xs,
    lineHeight: "14px",
  },
  actions: {
    position: "absolute",
    left: "8px",
    right: "8px",
    bottom: "8px",
    display: "flex",
    alignItems: "center",
    gap: "6px",
    padding: "4px",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    borderRadius: radius.round,
    backgroundColor: color.surface,
    pointerEvents: "auto",
  },
  restore: {
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    height: "28px",
    paddingInline: "12px",
    borderWidth: 0,
    borderRadius: radius.round,
    backgroundColor: color.ink,
    color: color.surface,
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: "16px",
    fontWeight: 600,
    whiteSpace: "nowrap",
    cursor: "pointer",
    transform: { default: "none", ":active": "scale(0.96)" },
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "2px",
  },
  delete: {
    display: "grid",
    placeItems: "center",
    width: "28px",
    height: "28px",
    flexShrink: 0,
    padding: 0,
    borderWidth: 0,
    borderRadius: radius.round,
    backgroundColor: { default: cardColor.tileButton, ":hover": cardColor.deleteHover },
    color: { default: color.ink, ":hover": cardColor.deleteInkHover },
    cursor: "pointer",
    transform: { default: "none", ":active": "scale(0.96)" },
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "2px",
  },
});
