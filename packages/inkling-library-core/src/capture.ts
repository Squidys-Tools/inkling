// What the browser extension posts to the app's loopback receiver, which
// validates every field again (apps/desktop/src/capture/payload.ts). A page
// capture sends the URL and title only; its content fields stay empty.
export interface PageCapturePayloadV1 {
  version: 1;
  kind: "page";
  url: string;
  title: string;
  defuddledHtml: string;
  text: string;
  author?: string;
  publishedDate?: string | null;
  imageUrls: string[];
}

/** Text the user selected on the page at `url`, saved as a quote. */
export interface QuoteCapturePayloadV1 {
  version: 1;
  kind: "quote";
  url: string;
  selection: string;
  attribution: string;
}

/** An image on the page at `url`; the app downloads it and keeps the page if it cannot. */
export interface ImageCapturePayloadV1 {
  version: 1;
  kind: "image";
  url: string;
  imageUrl: string;
  alt: string;
}

export type CapturePayloadV1 = PageCapturePayloadV1 | QuoteCapturePayloadV1 | ImageCapturePayloadV1;

/** Plain text saved without a page, for quick saves admitted through the companion inbox. */
export interface TextNoteCapturePayloadV1 {
  version: 1;
  kind: "note";
  text: string;
}

export type CaptureIntentPayloadV1 = CapturePayloadV1 | TextNoteCapturePayloadV1;

/**
 * One capture handed to inkling through `<library>/inbox/`. The companion writes this
 * envelope atomically and does not interpret the payload; inkling validates both again
 * on import. Readers accept every version they know and reject newer ones.
 */
export interface CaptureIntentV1 {
  version: 1;
  receivedAt: string;
  source: string;
  payload: CaptureIntentPayloadV1;
}

export type CaptureIntent = CaptureIntentV1;

// The app's receiver listens on the first of these that is free, and the extension
// tries each in turn, so neither side is ever told an address.
export const captureReceiverPorts = [17872, 27872, 37872];

// The companion has its own fixed port so it can accept captures while inkling is closed.
export const captureCompanionPort = 47872;

/** Where the extension hands the app the saves that went wrong, for its log. */
export const extensionFailuresPath = "/v1/extension-failures";
export const maxExtensionFailures = 20;
export const extensionFailureReasons = [
  // inkling answered but no longer accepts this browser's token.
  "refused",
  // inkling answered the save with an error status.
  "rejected",
  // inkling answered at first, then not the save.
  "lost",
  // The capture link cannot carry this save, and no inkling answered.
  "not-connected",
  // The browser would not open the capture link.
  "link-failed",
] as const;
/** What the extension remembers of a save that went wrong: never what was being saved. */
export type ExtensionFailure = {
  at: number;
  reason: (typeof extensionFailureReasons)[number];
  status?: number;
};

function cutUtf16Units(value: string, max: number) {
  if (value.length <= max) return value;
  const splitsPair =
    value.charCodeAt(max - 1) >= 0xd800 &&
    value.charCodeAt(max - 1) <= 0xdbff &&
    value.charCodeAt(max) >= 0xdc00 &&
    value.charCodeAt(max) <= 0xdfff;
  return value.slice(0, splitsPair ? max - 1 : max);
}

// Both receivers cut a capture with these, and the extension shows the same cut before it
// sends. The library rejects a quote or attribution longer than its limit in UTF-16 units.
export const cutCapture = {
  title: (value: string) => Array.from(value).slice(0, 500).join(""),
  quote: (value: string) => cutUtf16Units(value, 1_500),
  attribution: (value: string) => cutUtf16Units(value, 240),
};
