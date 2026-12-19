import * as stylex from "@stylexjs/stylex";
import { useNavigate } from "@tanstack/react-router";
import type { MouseEvent } from "react";
import { desktop } from "../desktop.ts";
import { reportActionError } from "./actionError.ts";
import { useCard } from "../library/cards.ts";
import { type CardView, cardView } from "../library/cardModel.ts";
import { useProcessing } from "../library/jobs.ts";
import { useLabelClock } from "../library/labelClock.ts";
import { menuPoint } from "../menu/contextMenu.tsx";
import { ArchivedControls } from "./ArchivedControls.tsx";
import { openCardMenu, openItem, openReader, retryProcessing } from "./cardActions.ts";
import { CardFace } from "./CardFace.tsx";
import { carryItems, endCarry } from "./itemDrag.ts";
import { selection, useIsSelected } from "../libraryView/selection.ts";

/** A click with Ctrl, Cmd or Shift on a card; true when the grid took it as a pick. */
export type Pick = (id: string, event: MouseEvent<HTMLElement>) => boolean;

/** A selected card carries the whole selection; any other card carries itself alone. */
function carried(id: string) {
  const picked = selection.get().ids;
  return picked.has(id) ? [...picked] : [id];
}

/** One cell of the masonry grid. It reads its card by id, so a change re-renders this cell only. */
export function GridCell({
  id,
  index,
  onPreview,
  onPick,
}: {
  id: string;
  index: number;
  onPreview: (id: string) => void;
  onPick: Pick;
}) {
  const card = useCard(id);
  const clock = useLabelClock();
  if (!card) return <div {...stylex.props(styles.gone)} />;
  const view = cardView(card, clock);
  return <LibraryCard view={view} index={index} onPreview={onPreview} onPick={onPick} />;
}

function LibraryCard({
  view,
  index,
  onPreview,
  onPick,
}: {
  view: CardView;
  index: number;
  onPreview: (id: string) => void;
  onPick: Pick;
}) {
  const navigate = useNavigate();
  const processing = useProcessing(view.id);
  const selected = useIsSelected(view.id);
  return (
    <CardFace
      view={view}
      index={index}
      processing={processing}
      dimmed={view.archived}
      onOpen={() => openItem(view, navigate)}
      onPreview={() => onPreview(view.id)}
      onRead={() => openReader(view, navigate)}
      onMenu={(event) => {
        event.preventDefault();
        void openCardMenu(view, menuPoint(event), navigate);
      }}
      onRetry={retryProcessing}
      onPick={(event) => onPick(view.id, event)}
      selected={selected}
      onDragStart={(event) => {
        // Spaces hold active items, so an archived card only leaves the window.
        if (!view.archived) carryItems(carried(view.id));
        if (!desktop) {
          event.dataTransfer.effectAllowed = "copy";
          return;
        }
        // Out of the window the drag is the item's file, which main starts; it carries the
        // card dragged, and over a Space in the sidebar it still files the whole selection.
        event.preventDefault();
        void desktop.startItemDrag(view.id).catch(() => {
          endCarry();
          reportActionError("Couldn’t drag this item out.");
        });
      }}
    >
      {view.archived && <ArchivedControls view={view} />}
    </CardFace>
  );
}

const styles = stylex.create({
  gone: { height: "1px" },
});
