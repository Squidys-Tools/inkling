import type { CaptureUrlInput, CreateNoteInput, SaveFileInput } from "@inkling/contracts";
import { withScheme } from "@inkling/contracts/capture";
import {
  clipKind,
  clipLine,
  linkLine,
  type QuickCaptureClip,
} from "@inkling/contracts/quick-capture";

/** The clipboard as it was when the panel opened, which is what Enter saves. */
export type QuickCaptureSnapshot =
  | { kind: "link"; url: string }
  | { kind: "text"; text: string }
  | { kind: "image"; png: () => Uint8Array }
  | { kind: "empty" };

type Image = { png: () => Uint8Array; thumbnail: () => string };

/** Reads the clipboard once: the snapshot stays in main, the panel gets only its summary. */
export function snapshotClipboard(
  text: string,
  image: Image | null,
): { snapshot: QuickCaptureSnapshot; clip: QuickCaptureClip } {
  const kind = clipKind({ text, hasImage: image !== null });
  if (kind === "link") {
    const url = text.trim();
    return { snapshot: { kind, url }, clip: { kind, url: linkLine(url) } };
  }
  if (kind === "text") return { snapshot: { kind, text }, clip: { kind, text: clipLine(text) } };
  if (kind === "image" && image)
    return { snapshot: { kind, png: image.png }, clip: { kind, thumbnail: image.thumbnail() } };
  return { snapshot: { kind: "empty" }, clip: { kind: "empty" } };
}

type Saved = Promise<{ id: string; existing?: boolean }>;
type Library = {
  captureUrl: (input: CaptureUrlInput) => Saved;
  createNote: (input: CreateNoteInput) => Saved;
  saveFile: (input: SaveFileInput) => Saved;
};

const captureSource = "quick capture";
const maxImageBytes = 50 * 1024 * 1024;

/**
 * Saves through the same library calls as pasting into the window. Only a note can hold the
 * person's own words today: copied text keeps them as its title, and an empty clipboard saves
 * them as the note itself. The panel offers no field for a link or a picture.
 */
export async function saveQuickCapture(
  snapshot: QuickCaptureSnapshot,
  note: string,
  library: Library,
) {
  const words = note.trim();
  switch (snapshot.kind) {
    case "link":
      return library.captureUrl({ sourceUrl: withScheme(snapshot.url), captureSource });
    case "text":
      return library.createNote({
        title: words || undefined,
        body: snapshot.text,
        metadata: { captureSource },
      });
    case "image": {
      const bytes = snapshot.png();
      if (bytes.length > maxImageBytes)
        throw new Error("This picture is larger than the 50 MB limit.");
      return library.saveFile({
        fileName: "Clipboard image.png",
        mimeType: "image/png",
        kind: "image",
        bytes,
      });
    }
    case "empty":
      if (!words) throw new Error("Write a note to save.");
      return library.createNote({ body: words, metadata: { captureSource } });
  }
}
