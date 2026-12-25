import "./globals.ts";
import { ingestUrl } from "../url-ingestion.ts";

/** Answers in JSON, as `packages/jobs/src/extract-url-thread.ts` answers in messages. */
async function readPage(url: string) {
  try {
    return JSON.stringify({ article: await ingestUrl(url) });
  } catch (error) {
    return JSON.stringify({
      error: error instanceof Error ? error.message : String(error),
      permanent: error instanceof Error && "permanent" in error && error.permanent === true,
    });
  }
}

Object.assign(globalThis, { readPage });
