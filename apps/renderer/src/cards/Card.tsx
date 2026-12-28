import * as stylex from "@stylexjs/stylex";
import { useNavigate } from "@tanstack/react-router";
import { type DragEvent, type KeyboardEvent, memo, type MouseEvent, useCallback } from "react";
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
import { carryItems, endCarry, useCarried } from "./itemDrag.ts";
import { showDragGhost } from "./DragGhost.tsx";
import { selection, toggled, useIsSelected } from "../libraryView/selection.ts";

/** A click with Ctrl, Cmd or Shift on a card; true when the grid took it as a pick. */
export type Pick = (id: string, event: MouseEvent<HTMLElement>) => boolean;

/** A selected card carries the whole selection; any other card carries itself alone. */
function carried(id: string) {
  const picked = selection.get().ids;
  return picked.has(id) ? [...picked] : [id];
}

/** One cell of the masonry grid. It reads its card by id, so a change re-renders this cell only. */
export const GridCell = memo(function GridCell({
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
});

const LibraryCard = memo(function LibraryCard({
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
  const inFlight = useCarried(view.id);

  const handleOpen = useCallback(() => openItem(view, navigate), [view, navigate]);
  const handlePreview = useCallback(() => onPreview(view.id), [onPreview, view.id]);
  const handleRead = useCallback(() => openReader(view, navigate), [view, navigate]);
  const handleMenu = useCallback(
    (event: MouseEvent<HTMLElement> | KeyboardEvent<HTMLElement>) => {
      event.preventDefault();
      void openCardMenu(view, menuPoint(event), navigate);
    },
    [view, navigate],
  );
  const handlePick = useCallback(
    (event: MouseEvent<HTMLElement>) => onPick(view.id, event),
    [onPick, view.id],
  );
  const handleToggle = useCallback(
    () => selection.set((state) => toggled(state, view.id)),
    [view.id],
  );
  const handleDragStart = useCallback(
    (event: DragEvent<HTMLElement>) => {
      // Spaces hold active items, so an archived card only leaves the window.
      const ids = view.archived ? [] : carried(view.id);
      if (ids.length > 0) carryItems(ids);
      if (!desktop) {
        event.dataTransfer.effectAllowed = "copy";
        showDragGhost(event, view, Math.max(ids.length, 1));
        return;
      }
      // Out of the window the drag is the item's file, which main starts; it carries the
      // card dragged, and over a Space in the sidebar it still files the whole selection.
      event.preventDefault();
      void desktop.startItemDrag(view.id).catch(() => {
        endCarry();
        reportActionError("Couldn’t drag this item out.");
      });
    },
    [view],
  );

  return (
    <CardFace
      view={view}
      index={index}
      processing={processing}
      dimmed={view.archived}
      onOpen={handleOpen}
      onPreview={handlePreview}
      onRead={handleRead}
      onMenu={handleMenu}
      onRetry={retryProcessing}
      onPick={handlePick}
      onToggle={handleToggle}
      selected={selected}
      carried={inFlight}
      onDragStart={handleDragStart}
    >
      {view.archived && <ArchivedControls view={view} />}
    </CardFace>
  );
});

const styles = stylex.create({
  gone: { height: "1px" },
});
