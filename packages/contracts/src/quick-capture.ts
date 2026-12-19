// The quick capture panel: a small window main opens with the global shortcut, which saves
// what the clipboard holds. Main reads and keeps the clipboard; the panel only shows a summary.

import { looksLikeUrl } from "./capture.ts";
import type { WindowState } from "./desktop.ts";
import type { PageAction, Platform } from "./shortcuts.ts";

/** What the panel shows of the clipboard: one line, or a small thumbnail, never the whole of it. */
export type QuickCaptureClip =
  | { kind: "link"; url: string }
  | { kind: "text"; text: string }
  | { kind: "image"; thumbnail: string }
  | { kind: "empty" };

export type QuickCaptureResult =
  | { status: "saved" | "existing" }
  | { status: "failed"; message: string };

/** What the panel's preload exposes as `window.inklingQuickCapture`. */
export type QuickCaptureBridge = {
  platform: Platform;
  /** Main reads the clipboard and sends its summary each time the shortcut opens the panel. */
  onOpen: (listener: (clip: QuickCaptureClip) => void) => () => void;
  /**
   * The page has drawn the clip it was sent, `height` CSS pixels tall, so main can size the
   * window to it and show it without a stale frame.
   */
  shown: (height: number) => void;
  /** Saves the clipboard as it was when the panel opened, with the note where the item can hold one. */
  save: (note: string) => Promise<QuickCaptureResult>;
  dismiss: () => void;
  /** Programs drive the panel while it is open, as they drive the library window. */
  onAction: (listener: (action: PageAction) => void) => () => void;
  answerWindowState: (provider: () => WindowState) => () => void;
};

/** The longest note the panel takes; a one-line field, longer than any line a person types. */
export const quickCaptureNoteLimit = 1_000;

/** The kind of clip: text wins over a picture, since apps that copy text often add a picture of it. */
export function clipKind({ text, hasImage }: { text: string; hasImage: boolean }) {
  const value = text.trim();
  if (value) return looksLikeUrl(value) ? "link" : "text";
  return hasImage ? "image" : "empty";
}

/** The clip as one line for the panel. */
export function clipLine(text: string, max = 200) {
  const characters = Array.from(text.replace(/\s+/gu, " ").trim());
  return characters.length > max
    ? `${characters.slice(0, max - 1).join("")}…`
    : characters.join("");
}
