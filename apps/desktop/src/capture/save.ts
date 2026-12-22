import {
  type CaptureUrlInput,
  type CreateNoteInput,
  type CreateQuoteInput,
  LibraryError,
  type SaveFileInput,
  UNSUPPORTED_IMAGE_ERROR,
} from "@inkling/contracts";
import type { FailedCapture } from "@inkling/contracts/desktop";
import { log } from "@inkling/rpc-electron/log";
import { type OutsideCapture, parseDeepLink } from "./deep-link.ts";

// `existing` marks a capture the library already had: it saved nothing new.
type Saved = Promise<{ id: string; existing?: boolean }>;
type Library = {
  captureUrl: (input: CaptureUrlInput) => Saved;
  createNote: (input: CreateNoteInput) => Saved;
  createQuote: (input: CreateQuoteInput) => Saved;
  saveFile: (input: SaveFileInput) => Saved;
};
type DownloadImage = (url: string) => Promise<Omit<SaveFileInput, "kind">>;

const defaultCaptureSource = "browser extension";

/** Saves one capture admitted outside the renderer: a deep link, the receiver, or the inbox. */
export async function saveCapture(...input: Parameters<typeof save>) {
  const [{ kind }] = input;
  const started = performance.now();
  const saved = await save(...input);
  log("info", "saved from outside the app", {
    kind,
    alreadyHere: saved.existing || undefined,
    took: Math.round(performance.now() - started),
  });
  return saved;
}

async function save(
  capture: OutsideCapture,
  library: Library,
  downloadImage: DownloadImage,
  captureSource = defaultCaptureSource,
) {
  if (capture.kind === "quote") {
    return library.createQuote({
      body: capture.selection,
      attribution: capture.attribution || undefined,
      sourceUrl: capture.url,
      metadata: { captureSource },
    });
  }
  if (capture.kind === "url") {
    return library.captureUrl({ sourceUrl: capture.url, title: capture.title, captureSource });
  }
  if (capture.kind === "note") {
    return library.createNote({ body: capture.text, metadata: { captureSource } });
  }
  let image: Omit<SaveFileInput, "kind">;
  try {
    image = await downloadImage(capture.imageUrl);
  } catch (error) {
    log("warn", "an image could not be downloaded, so its page was saved", {}, error);
    // Hotlink protection or a non-image answer: the page itself is still worth keeping.
    return library.captureUrl({ sourceUrl: capture.pageUrl, captureSource });
  }
  try {
    return await library.saveFile({ ...image, kind: "image" });
  } catch (error) {
    // Inspection proves these bytes are not an image before anything is stored.
    if (error instanceof LibraryError && error.code === UNSUPPORTED_IMAGE_ERROR) {
      return library.captureUrl({ sourceUrl: capture.pageUrl, captureSource });
    }
    throw error;
  }
}

/**
 * Saves each `inkling://` link through the library in the order they arrived.
 * A link that is not a capture is ignored; one the library could not save goes
 * to `onFailure`, so the window can say so, and one it already had to `onExisting`.
 */
export function deepLinkInbox({
  library,
  downloadImage,
  onFailure,
  onExisting,
}: {
  library: () => Promise<Library>;
  downloadImage: DownloadImage;
  onFailure: (failure: FailedCapture) => void;
  onExisting: (itemId: string) => void;
}) {
  let queue = Promise.resolve();
  return (link: string) => {
    const capture = parseDeepLink(link);
    if (!capture) return queue;
    const url = capture.kind === "image" ? capture.pageUrl : capture.url;
    queue = queue
      .then(async () => {
        const saved = await saveCapture(capture, await library(), downloadImage);
        if (saved.existing) onExisting(saved.id);
      })
      .catch((error: unknown) =>
        onFailure({
          url,
          message: error instanceof Error ? error.message : "The capture could not be saved.",
        }),
      );
    return queue;
  };
}
