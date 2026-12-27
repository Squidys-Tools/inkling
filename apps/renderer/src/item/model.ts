import type { ItemRecord } from "inkling-library-core";
import { videoLinkFromSourceUrl } from "inkling-library-core/web/video-links";
import { assetUrl } from "../library/assets.ts";
import { cardFromDetail, noDescription, toCardView } from "../library/cardModel.ts";
import { infoText } from "./infoText.ts";
import { readingBlocks } from "./readingText.ts";

const positive = (value: unknown) =>
  typeof value === "number" && Number.isFinite(value) && value > 0 ? value : undefined;

function xPostId(value: unknown) {
  if (!value || typeof value !== "object" || !("postId" in value)) return undefined;
  return typeof value.postId === "string" ? value.postId : undefined;
}

const text = (value: unknown) => (typeof value === "string" ? value.trim() : "");

// Words for the stage when the item has no picture to show: a note's body, an article's
// extracted text or else its summary, a file's description. Not the card's stand-in for none.
function wordsOf(detail: ItemRecord, card: ReturnType<typeof toCardView>) {
  if (card.image || card.post) return null;
  if (card.kind === "Note") return { text: detail.body, markdown: true };
  if (card.kind === "Article") {
    const extracted = text(detail.metadata.extractedText) || text(detail.metadata.text);
    return { text: extracted || text(detail.description), markdown: false };
  }
  if (card.kind === "File") return { text: text(detail.description), markdown: false };
  return null;
}

function readingOf(detail: ItemRecord, card: ReturnType<typeof toCardView>) {
  const words = wordsOf(detail, card);
  const reading = words && readingBlocks(card.title, words.text, { markdown: words.markdown });
  return reading && reading.blocks.length > 0 ? reading : null;
}

const strings = (value: unknown) =>
  Array.isArray(value) ? value.filter((entry): entry is string => typeof entry === "string") : [];

/** Where an imported link came from, and the tags, folder and note it had there. */
function importedOf(value: unknown) {
  if (!value || typeof value !== "object" || !("from" in value) || typeof value.from !== "string")
    return undefined;
  return {
    from: value.from,
    tags: strings("tags" in value ? value.tags : undefined),
    folder: strings("folder" in value ? value.folder : undefined),
    note: "note" in value && typeof value.note === "string" ? value.note.trim() : "",
  };
}

/** The card's view of an item, plus what only the item view shows. */
export function describeItem(detail: ItemRecord) {
  const card = toCardView(cardFromDetail(detail));
  const width = positive(detail.metadata.mediaWidth);
  const height = positive(detail.metadata.mediaHeight);
  return {
    ...card,
    description:
      card.kind === "Image" || card.kind === "PDF"
        ? infoText(detail)
        : card.description === noDescription
          ? ""
          : card.description,
    /** The full-size file: the original image, the PDF, a local video. */
    file:
      card.kind === "Image" || card.kind === "PDF" || card.kind === "Video"
        ? assetUrl(detail.localAssetPath)
        : undefined,
    hasFile: Boolean(detail.localAssetPath),
    size: width && height ? { width, height } : undefined,
    palette: detail.palette ?? [],
    ocrText: detail.ocrText.trim(),
    note: detail.note,
    xPostId: card.isXPost ? xPostId(detail.metadata.social) : undefined,
    // Rebuilt from the video id alone, so no other part of the saved URL reaches the frame.
    video: card.isVideoLink ? (videoLinkFromSourceUrl(detail.sourceUrl) ?? undefined) : undefined,
    /** Words the stage sets as a page in place of the card's artwork, when it has some. */
    reading: readingOf(detail, card),
    imported: importedOf(detail.metadata.imported),
  };
}

export type DescribedItem = ReturnType<typeof describeItem>;
