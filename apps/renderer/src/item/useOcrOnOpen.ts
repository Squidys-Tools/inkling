import type { ItemRecord } from "inkling-library-core";
import { useEffect } from "react";
import { libraryClient } from "../library/connection.ts";

// Once per item per session: a failed or empty run is not retried on every open.
const requested = new Set<string>();

// The jobs that read the text of a picture or a PDF (`job_kind` in inkling-protocol).
const READING_JOBS = new Set(["ocr-image", "extract-pdf", "ocr-pdf"]);

/** Opening an image or PDF with no text and no OCR job asks the library to read it. */
export function useOcrOnOpen(detail: ItemRecord | null | undefined) {
  const id = detail?.id;
  const kind = detail?.kind.toLowerCase();
  const needsText = kind === "image" || kind === "pdf" ? !detail?.ocrText.trim() : false;
  useEffect(() => {
    if (!id || !needsText || requested.has(id)) return;
    requested.add(id);
    void libraryClient()
      .then(async (client) => {
        const jobs = await client.jobsFor({ itemIds: [id] });
        if (!jobs.some((job) => READING_JOBS.has(job.kind))) await client.runOcr({ itemId: id });
      })
      .catch(() => requested.delete(id));
  }, [id, needsText]);
}
