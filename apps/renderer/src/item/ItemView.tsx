import type { LibraryCard } from "inkling-library-core";
import * as stylex from "@stylexjs/stylex";
import { Button, Kbd } from "inkling-ui";
import { color, font, itemColor, motion, radius, space, text } from "inkling-ui/tokens.stylex";
import { type RefObject, useEffect, useEffectEvent, useRef, useState } from "react";
import { controlsOnRight } from "../desktop.ts";
import { reportActionError } from "../cards/actionError.ts";
import { confirmDeleteForever, setArchived } from "../cards/cardActions.ts";
import { handleCommand } from "../shell/commands.ts";
import { notify } from "../notifications/toasts.ts";
import { type LibraryClient, libraryClient } from "../library/connection.ts";
import { errorMessage } from "../library/errors.ts";
import { refreshJobs } from "../library/jobs.ts";
import { search } from "../library/search.ts";
import { setInSpace, useSpaces } from "../library/spaces.ts";
import { showWrittenCard } from "../library/writes.ts";
import { revealCard } from "../libraryView/gridSequence.ts";
import { ActionBar } from "./ActionBar.tsx";
import { InfoPanel, ItemHeading, Palette, paletteOf } from "./InfoPanel.tsx";
import { findCard } from "./itemFlight.ts";
import { describeItem } from "./model.ts";
import { useItemNavigation, useReaderNavigation } from "./navigation.ts";
import { useItem, useMemberships } from "./queries.ts";
import { SimilarPanel } from "./SimilarPanel.tsx";
import { preloadPdfViewer, Stage } from "./Stage.tsx";
import { useEscape } from "./useEscape.ts";
import { useGridSteps } from "./useGridSteps.ts";
import { useOpenMotion } from "./useOpenMotion.ts";
import { useOcrOnOpen } from "./useOcrOnOpen.ts";
import { styles } from "./itemViewStyles.ts";

/** An open item: its media on the dotted stage and the inspector beside it, over the library. */
export function ItemView({ id }: { id: string }) {
  const viewRef = useRef<HTMLDivElement>(null);
  const navigation = useItemNavigation();
  useOpenMotion(id, viewRef);

  // Closing hands focus back to the card, unless the user already moved it elsewhere. The card
  // of an item stepped to may be far down the grid, which scrolls to it.
  const shownId = useRef(id);
  useEffect(() => {
    shownId.current = id;
  }, [id]);
  useEffect(
    () => () => {
      if (document.activeElement !== document.body && document.activeElement) return;
      if (!revealCard(shownId.current)) findCard(shownId.current)?.focus({ preventScroll: true });
    },
    [],
  );

  return (
    <div ref={viewRef} data-escape-scope {...stylex.props(styles.view)}>
      <div data-flight="scrim" {...stylex.props(styles.scrim)} />
      <div data-flight="backdrop" {...stylex.props(styles.backdrop)} />
      <ItemBody
        key={id}
        id={id}
        viewRef={viewRef}
        onClose={navigation.close}
        onOpenSimilar={navigation.openSimilar}
        onStep={navigation.step}
      />
      <img hidden alt="" data-flight="clone" {...stylex.props(styles.clone)} />
    </div>
  );
}

function ItemBody({
  id,
  viewRef,
  onClose,
  onOpenSimilar,
  onStep,
}: {
  id: string;
  viewRef: RefObject<HTMLDivElement | null>;
  onClose: () => void;
  onOpenSimilar: (id: string) => void;
  onStep: (id: string) => void;
}) {
  const readerNavigation = useReaderNavigation();
  const query = useItem(id);
  const memberships = useMemberships(id);
  const regularSpaces = useSpaces().filter((space) => space.kind === "regular");
  const [section, setSection] = useState<Section>("info");
  // Similar items load once the user heads for them, not on every open.
  const [similarWanted, setSimilarWanted] = useState(false);
  const [scroller, setScroller] = useState<HTMLDivElement | null>(null);
  const [similar, setSimilar] = useState<HTMLElement | null>(null);
  const pinned = useRef<HTMLDivElement>(null);
  const [pdfOpen, setPdfOpen] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const closeButton = useRef<HTMLButtonElement>(null);
  const detail = query.data;
  const item = detail ? describeItem(detail) : null;

  useEscape(() => (pdfOpen ? setPdfOpen(false) : onClose()));
  // The open PDF keeps Left and Right for its pages.
  useGridSteps(id, !pdfOpen, onStep);
  useOcrOnOpen(detail);
  useEffect(() => {
    void refreshJobs([id]);
    closeButton.current?.focus({ preventScroll: true });
  }, [id]);
  useEffect(() => {
    if (item?.kind === "PDF") preloadPdfViewer();
  }, [item?.kind]);

  // An item deleted while open (here or from anywhere else) closes its view.
  const closeOnRemoval = useEffectEvent(onClose);
  const seen = useRef(false);
  useEffect(() => {
    if (detail) seen.current = true;
    else if (detail === null && seen.current) closeOnRemoval();
  }, [detail]);

  /** Runs a write and reports whether it worked; the library's change event redraws the item. */
  const act = (action: (client: LibraryClient) => Promise<unknown>) =>
    libraryClient()
      .then(action)
      .then(
        () => {
          setActionError(null);
          return true;
        },
        (error: unknown) => {
          setActionError(errorMessage(error));
          reportActionError(errorMessage(error));
          return false;
        },
      );

  /** A write that answers with the item's card, shown at once. */
  const write = (action: (client: LibraryClient) => Promise<LibraryCard>) =>
    act(async (client) => showWrittenCard(await action(client)));

  const trash = () => void setArchived(id, true).then((moved) => moved && onClose());
  const trashFromKeys = useEffectEvent(() => {
    // Not while a menu or dialog it opened, which render outside the view, has focus.
    const focused = document.activeElement;
    if (!focused || focused === document.body || viewRef.current?.contains(focused)) trash();
  });
  const trashable = item !== null && !item.archived;
  useEffect(
    () => (trashable ? handleCommand("moveToTrash", () => trashFromKeys()) : undefined),
    [trashable],
  );

  // Not the card menu's deleteForever: a failure here also shows in the Info panel.
  const deleteForever = async (title: string) => {
    if ((await confirmDeleteForever(title)) && (await act((client) => client.deleteItem({ id }))))
      notify("Deleted permanently", { description: title });
  };

  useEffect(() => {
    if (!scroller || !similar) return;
    // The section starts flush with the fold, which an observer counts as touching.
    const approached = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) setSimilarWanted(true);
      },
      { root: scroller, rootMargin: "0px 0px -8px 0px" },
    );
    // The page ends with Similar and no filler, so a short section can't scroll up to the
    // fold; the end of the scroll counts as having reached it.
    let inHalf = false;
    const settle = () => {
      const atEnd = scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 1;
      setSection(inHalf || atEnd ? "similar" : "info");
    };
    const reached = new IntersectionObserver(
      (entries) => {
        inHalf = entries.some((entry) => entry.isIntersecting);
        settle();
      },
      { root: scroller, rootMargin: "0px 0px -50% 0px" },
    );
    approached.observe(similar);
    reached.observe(similar);
    scroller.addEventListener("scroll", settle, { passive: true });
    return () => {
      approached.disconnect();
      reached.disconnect();
      scroller.removeEventListener("scroll", settle);
    };
  }, [scroller, similar]);

  const goTo = (target: Section) => {
    if (target === "similar") setSimilarWanted(true);
    const below = (similar?.offsetTop ?? 0) - (pinned.current?.offsetHeight ?? 0);
    scroller?.scrollTo({ top: target === "info" ? 0 : below });
  };

  const swatches = item ? paletteOf(item) : [];
  const memberOf = memberships.data ?? [];
  const status =
    (query.isLoadingError && errorMessage(query.error)) ??
    (detail === null ? "This item is no longer in your library." : null);

  return (
    <div {...stylex.props(styles.layout)}>
      <div data-flight="cell" {...stylex.props(styles.cell)}>
        <div data-flight="ground" {...stylex.props(styles.ground)} />
        <div data-flight="content" {...stylex.props(styles.stage, pdfOpen && styles.stageDocument)}>
          {item && (
            <Stage
              item={item}
              pdfOpen={pdfOpen}
              onClosePdf={() => setPdfOpen(false)}
              onOpenFull={
                item.kind === "Note"
                  ? () => readerNavigation.openFromItem(id, "/item/$id/write")
                  : item.hasArticleContent
                    ? () => readerNavigation.openFromItem(id)
                    : undefined
              }
            />
          )}
        </div>
      </div>
      <div
        data-flight="panel"
        {...stylex.props(styles.inspector, controlsOnRight && styles.besideControls)}
      >
        <div data-flight="shadow" aria-hidden="true" {...stylex.props(styles.panelShadow)} />
        <div data-flight="details" {...stylex.props(styles.details)}>
          <header {...stylex.props(styles.header, controlsOnRight && styles.clearControls)}>
            {item && (
              <nav aria-label="Item sections" {...stylex.props(styles.tabs)}>
                {sections.map(({ id: target, label }) => (
                  <button
                    key={target}
                    type="button"
                    aria-current={section === target ? "true" : undefined}
                    data-control={`section-${target}`}
                    onClick={() => goTo(target)}
                    {...stylex.props(styles.tab, section === target && styles.tabActive)}
                  >
                    {label}
                  </button>
                ))}
              </nav>
            )}
            <Button
              ref={closeButton}
              aria-label="Close"
              title="Close (Esc)"
              data-bench="item-close"
              data-control="close-item"
              style={styles.close}
              onClick={onClose}
            >
              {/* Beside the window's buttons there is room for the word only. */}
              Close {!controlsOnRight && <Kbd>esc</Kbd>}
            </Button>
          </header>
          {status && (
            <p role="alert" {...stylex.props(styles.status)}>
              {status}
            </p>
          )}
          {item && (
            <>
              <div ref={setScroller} tabIndex={-1} {...stylex.props(styles.scroller)}>
                <div {...stylex.props(styles.page)}>
                  <div aria-hidden="true" {...stylex.props(styles.firstScreen)} />
                  <div {...stylex.props(styles.heading)}>
                    <ItemHeading
                      item={item}
                      onRename={(title) => void write((client) => client.updateItem({ id, title }))}
                    />
                  </div>
                  {swatches.length > 0 && (
                    <div ref={pinned} {...stylex.props(styles.pinned)}>
                      <Palette swatches={swatches} />
                    </div>
                  )}
                  <div {...stylex.props(styles.info, swatches.length > 0 && styles.underPalette)}>
                    <InfoPanel
                      item={item}
                      filedIn={regularSpaces.filter((space) => memberOf.includes(space.id))}
                      onSaveNote={(note) => write((client) => client.updateItem({ id, note }))}
                      onEditNote={() => readerNavigation.openFromItem(id, "/item/$id/write")}
                      onOpenPdf={() => setPdfOpen(true)}
                      onRead={() => readerNavigation.openFromItem(id)}
                      onSearch={(text) => {
                        search.setQuery(text);
                        void search.submit();
                        onClose();
                      }}
                    />
                    {actionError && <p {...stylex.props(styles.error)}>{actionError}</p>}
                  </div>
                  <section
                    ref={setSimilar}
                    aria-label="Similar"
                    {...stylex.props(styles.similar, swatches.length > 0 && styles.similarPinned)}
                  >
                    {similarWanted && <SimilarPanel item={item} onOpen={onOpenSimilar} />}
                  </section>
                </div>
              </div>
              <ActionBar
                item={item}
                spaces={regularSpaces}
                memberOf={memberOf}
                onToggleSpace={(spaceId, filed) => void setInSpace(spaceId, id, filed)}
                onTrash={trash}
                onRestore={() => void setArchived(id, false)}
                onDelete={() => void deleteForever(item.title)}
              />
            </>
          )}
        </div>
      </div>
    </div>
  );
}

type Section = "info" | "similar";
const sections: readonly { id: Section; label: string }[] = [
  { id: "info", label: "Info" },
  { id: "similar", label: "Similar" },
];

const narrow = "@media (max-width: 780px)";
