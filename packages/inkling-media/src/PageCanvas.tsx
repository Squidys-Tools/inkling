import * as stylex from "@stylexjs/stylex";
import type { PDFDocumentProxy } from "pdfjs-dist";
import { useEffect, useRef, useState } from "react";

/**
 * One page drawn into a canvas while it is near the visible part of `root`.
 * Far pages hold no canvas, so a long PDF keeps only a few drawn at once.
 */
export function PageCanvas({
  document,
  number,
  scale,
  root,
}: {
  document: PDFDocumentProxy;
  number: number;
  scale: number;
  root: HTMLElement | null;
}) {
  const [near, setNear] = useState(false);
  const [holder, setHolder] = useState<HTMLSpanElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    if (!holder || !root) return;
    const observer = new IntersectionObserver(
      ([entry]) => setNear(entry?.isIntersecting ?? false),
      {
        root,
        rootMargin: "50% 0px",
      },
    );
    observer.observe(holder);
    return () => observer.disconnect();
  }, [holder, root]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!near || !canvas) return;
    const drawing = new AbortController();
    const { signal } = drawing;
    void (async () => {
      const page = await document.getPage(number);
      if (signal.aborted) return;
      const viewport = page.getViewport({ scale });
      const ratio = window.devicePixelRatio || 1;
      canvas.width = Math.floor(viewport.width * ratio);
      canvas.height = Math.floor(viewport.height * ratio);
      const task = page.render({
        canvas,
        viewport,
        transform: ratio === 1 ? undefined : [ratio, 0, 0, ratio, 0, 0],
      });
      signal.addEventListener("abort", () => task.cancel(), { once: true });
      await task.promise;
    })().catch((error: unknown) => {
      // A cancelled draw is a page that scrolled away or changed scale; the next draw replaces it.
      if (!(error instanceof Error && error.name === "RenderingCancelledException"))
        console.warn(`Couldn’t draw page ${number}`, error);
    });
    return () => drawing.abort();
  }, [near, document, number, scale]);

  return (
    <span ref={setHolder} {...stylex.props(styles.holder)}>
      {near && <canvas ref={canvasRef} {...stylex.props(styles.canvas)} />}
    </span>
  );
}

const styles = stylex.create({
  holder: { position: "absolute", inset: 0 },
  canvas: { display: "block", width: "100%", height: "100%" },
});
