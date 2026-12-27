import { getDocument, GlobalWorkerOptions, type PDFDocumentProxy } from "pdfjs-dist";
import pdfWorkerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import type { PageSize } from "./pdfLayout.ts";

let workerConfigured = false;

export function ensurePdfWorker(): void {
  if (workerConfigured) return;
  GlobalWorkerOptions.workerSrc = pdfWorkerUrl;
  workerConfigured = true;
}

export type LoadedPdfDocument = {
  document: PDFDocumentProxy;
  sizes: PageSize[];
};

export function loadPdfDocument(
  url: string,
  onProgress?: (percent: number) => void,
): { promise: Promise<LoadedPdfDocument>; destroy: () => Promise<void> } {
  ensurePdfWorker();
  const task = getDocument({ url });
  task.onProgress = ({ loaded, total }: { loaded: number; total: number }) => {
    if (total > 0) onProgress?.(Math.round((loaded / total) * 100));
  };
  const promise = task.promise.then(async (document) => {
    const pages = Array.from({ length: document.numPages }, (_, at) => at + 1);
    const sizes = await Promise.all(
      pages.map(async (number) => {
        const { width, height } = (await document.getPage(number)).getViewport({ scale: 1 });
        return { width, height };
      }),
    );
    return { document, sizes };
  });
  return {
    promise,
    destroy: () => task.destroy(),
  };
}
