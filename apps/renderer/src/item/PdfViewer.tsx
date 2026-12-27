import * as stylex from "@stylexjs/stylex";
import { useHotkeys } from "@tanstack/react-hotkeys";
import {
  clampPdfZoom,
  computeFitZoom,
  computePageColumn,
  computePageJumpTop,
  loadPdfDocument,
  PageCanvas,
  PDF_MAX_ZOOM,
  PDF_MIN_ZOOM,
  PDF_PAGE_GAP,
  PDF_RING_INSET,
  PDF_THUMB_WIDTH,
  PDF_ZOOM_STEP,
  resolveVisiblePageIndex,
  type PageSize,
} from "inkling-media";
import { Button, Glass, IconButton } from "inkling-ui";
import { Icon, XIcon } from "inkling-ui/icons";
import type { PDFDocumentProxy } from "pdfjs-dist";
import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { ScrollArea } from "../reader/ScrollArea.tsx";
import { styles } from "./pdfViewerStyles.ts";
import { SizeStepper } from "./SizeStepper.tsx";

type ViewerState =
  | { phase: "loading"; percent: number | null }
  | { phase: "error"; message: string }
  | { phase: "ready"; document: PDFDocumentProxy };

const glide = (): ScrollBehavior =>
  window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth";
const failure = (error: unknown, fallback: string) =>
  error instanceof Error && error.message ? error.message : fallback;

/** Reads a saved PDF on the item stage: every page in one scrolling column, with a page rail. */
export function PdfViewer({
  url,
  title,
  onClose,
}: {
  url: string;
  title: string;
  onClose: () => void;
}) {
  const [state, setState] = useState<ViewerState>({ phase: "loading", percent: null });
  const [sizes, setSizes] = useState<PageSize[]>([]);
  const [zoom, setZoom] = useState<number | null>(null);
  const [width, setWidth] = useState(0);
  const [current, setCurrent] = useState(1);
  const [scroller, setScroller] = useState<HTMLDivElement | null>(null);
  const [rail, setRail] = useState<HTMLElement | null>(null);
  const anchor = useRef<{ index: number; within: number } | null>(null);
  const target = useRef<number | null>(null);
  const [ring, setRing] = useState<{ top: number; height: number } | null>(null);

  useEffect(() => {
    let cancelled = false;
    const loader = loadPdfDocument(url, (percent) => {
      if (!cancelled) setState({ phase: "loading", percent });
    });
    loader.promise
      .then(({ document, sizes: read }) => {
        if (cancelled) return;
        setSizes(read);
        setState({ phase: "ready", document });
      })
      .catch((error: unknown) => {
        if (!cancelled)
          setState({ phase: "error", message: failure(error, "Couldn’t open this PDF.") });
      });
    return () => {
      cancelled = true;
      void loader.destroy();
    };
  }, [url]);

  useEffect(() => {
    if (!scroller) return;
    const observer = new ResizeObserver(([entry]) => {
      if (entry) setWidth(entry.contentRect.width);
    });
    observer.observe(scroller);
    return () => observer.disconnect();
  }, [scroller]);

  const pageCount = sizes.length;
  const scale = zoom ?? computeFitZoom(sizes, width);
  const { heights, tops } = computePageColumn(sizes, scale);

  const follow = () => {
    if (!scroller || pageCount === 0) return;
    const index = resolveVisiblePageIndex(
      tops,
      scroller.scrollTop,
      scroller.clientHeight,
      scroller.scrollHeight,
    );
    anchor.current = {
      index,
      within: (scroller.scrollTop - tops[index]!) / Math.max(1, heights[index]!),
    };
    if (target.current === null) setCurrent(index + 1);
  };

  const settle = useEffectEvent(() => {
    target.current = null;
    follow();
  });
  useEffect(() => {
    if (!scroller) return;
    const release = () => (target.current = null);
    scroller.addEventListener("scrollend", settle);
    scroller.addEventListener("wheel", release, { passive: true });
    return () => {
      scroller.removeEventListener("scrollend", settle);
      scroller.removeEventListener("wheel", release);
    };
  }, [scroller]);

  const restore = useEffectEvent((view: HTMLDivElement) => {
    const at = anchor.current;
    if (!at || tops[at.index] === undefined) return;
    view.scrollTo({
      top: tops[at.index]! + at.within * heights[at.index]!,
      left: (view.scrollWidth - view.clientWidth) / 2,
    });
  });
  useLayoutEffect(() => {
    if (scroller) restore(scroller);
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- runs only when the scale changes; tops and heights follow it.
  }, [scale, scroller]);

  const placeRing = useEffectEvent((nav: HTMLElement, page: number) => {
    const thumb = nav.querySelector<HTMLElement>(`[data-page="${page}"]`);
    if (!thumb) return;
    setRing({
      top: thumb.offsetTop - PDF_RING_INSET,
      height: thumb.offsetHeight + PDF_RING_INSET * 2,
    });
    const hidden =
      thumb.offsetTop - PDF_PAGE_GAP < nav.scrollTop ||
      thumb.offsetTop + thumb.offsetHeight + PDF_PAGE_GAP > nav.scrollTop + nav.clientHeight;
    if (hidden)
      nav.scrollTo({
        top: thumb.offsetTop + thumb.offsetHeight / 2 - nav.clientHeight / 2,
        behavior: glide(),
      });
  });
  useEffect(() => {
    // oxlint-disable-next-line react/set-state-in-effect -- the ring is placed from the thumbnail's measured layout.
    if (rail && pageCount > 0) placeRing(rail, current);
  }, [current, rail, pageCount]);

  const goTo = (page: number) => {
    const next = Math.min(Math.max(1, page), Math.max(1, pageCount));
    const top = tops[next - 1];
    const height = heights[next - 1];
    if (!scroller || top === undefined || height === undefined) return;
    const dest = computePageJumpTop(top, height, scroller.clientHeight, scroller.scrollHeight);
    if (Math.abs(dest - scroller.scrollTop) >= 1) {
      target.current = next;
      scroller.scrollTo({ top: dest, behavior: glide() });
    }
    setCurrent(next);
  };
  useHotkeys(
    [
      { hotkey: "ArrowLeft", callback: () => goTo(current - 1) },
      { hotkey: "PageUp", callback: () => goTo(current - 1) },
      { hotkey: "ArrowRight", callback: () => goTo(current + 1) },
      { hotkey: "PageDown", callback: () => goTo(current + 1) },
    ],
    { ignoreDefaultPrevented: true },
  );

  const resize = (next: number) => setZoom(clampPdfZoom(next));
  const pages = sizes.map((size, index) => ({ number: index + 1, size }));
  const pdf = state.phase === "ready" ? state.document : null;
  const railed = pdf !== null && pageCount > 1;

  return (
    <section aria-label={title} {...stylex.props(styles.viewer)}>
      {railed && (
        <nav ref={setRail} aria-label="Pages" {...stylex.props(styles.rail)}>
          {pages.map(({ number, size }) => (
            <button
              data-control={`pdf-page-${number}`}
              key={number}
              type="button"
              data-page={number}
              aria-label={`Page ${number}`}
              aria-current={current === number ? "page" : undefined}
              onClick={() => goTo(number)}
              {...stylex.props(
                styles.thumb,
                styles.box(PDF_THUMB_WIDTH, Math.round((size.height / size.width) * PDF_THUMB_WIDTH)),
                current === number && styles.thumbCurrent,
              )}
            >
              <PageCanvas
                document={pdf}
                number={number}
                scale={PDF_THUMB_WIDTH / size.width}
                root={rail}
              />
            </button>
          ))}
          {ring && (
            <span
              aria-hidden="true"
              {...stylex.props(styles.indicator, styles.place(ring.top, ring.height))}
            />
          )}
        </nav>
      )}
      <ScrollArea
        viewportRef={setScroller}
        onScroll={follow}
        style={[styles.scroller, railed && styles.besideRail]}
        viewportStyle={styles.viewport}
      >
        {state.phase === "loading" && (
          <p role="status" {...stylex.props(styles.status)}>
            {state.percent === null ? "Loading…" : `Loading ${state.percent}%`}
          </p>
        )}
        {state.phase === "error" && (
          <p role="alert" {...stylex.props(styles.status, styles.error)}>
            {state.message}
          </p>
        )}
        {pdf && width > 0 && (
          <div {...stylex.props(styles.column)}>
            {pages.map(({ number, size }) => (
              <div
                key={number}
                aria-label={`Page ${number} of ${pageCount}`}
                role="img"
                {...stylex.props(
                  styles.page,
                  styles.box(Math.floor(size.width * scale), heights[number - 1]!),
                )}
              >
                <PageCanvas document={pdf} number={number} scale={scale} root={scroller} />
              </div>
            ))}
          </div>
        )}
      </ScrollArea>
      {pdf && (
        <>
          <div {...stylex.props(styles.controls)}>
            <Glass style={[styles.pill, styles.zoom]}>
              <SizeStepper
                control="pdf-zoom"
                label="Zoom"
                percent={Math.round(scale * 100)}
                canShrink={scale > PDF_MIN_ZOOM}
                canGrow={scale < PDF_MAX_ZOOM}
                onShrink={() => resize(scale - PDF_ZOOM_STEP)}
                onGrow={() => resize(scale + PDF_ZOOM_STEP)}
              />
              {zoom !== null && (
                <Button data-control="pdf-fit" style={styles.fit} onClick={() => setZoom(null)}>
                  Fit
                </Button>
              )}
            </Glass>
            <Glass style={[styles.pill, styles.closeGlass]}>
              <IconButton
                data-control="close-pdf"
                label="Close PDF (Esc)"
                icon={<Icon icon={XIcon} size={14} />}
                style={styles.round}
                onClick={onClose}
              />
            </Glass>
          </div>
          <Glass
            aria-hidden="true"
            style={[styles.pill, styles.count, railed && styles.countBesideRail]}
          >
            Page {current} <span {...stylex.props(styles.of)}>of {pageCount}</span>
          </Glass>
        </>
      )}
    </section>
  );
}
