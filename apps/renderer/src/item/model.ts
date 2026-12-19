import type { ItemRecord } from "@inkling/contracts";
import { videoLinkFromSourceUrl } from "@inkling/ingestion/video-links";
import { assetUrl } from "../library/assets.ts";
import { cardFromDetail, toCardView } from "../library/cardModel.ts";
import { infoText } from "./infoText.ts";
import { readingParagraphs } from "./readingText.ts";

const positive = (value: unknown) =>
  typeof value === "number" && Number.isFinite(value) && value > 0 ? value : undefined;

function xPostId(value: unknown) {
  if (!value || typeof value !== "object" || !("postId" in value)) return undefined;
  return typeof value.postId === "string" ? value.postId : undefined;
}

const text = (value: unknown) => (typeof value === "string" ? value.trim() : "");

// Words for the stage when the item has no picture to show: a note's body, an article's
// extracted text or else its summary, a file's description. Not the card's "Saved to your
// mind." stand-in, which is no one's words.
function readingText(detail: ItemRecord, card: ReturnType<typeof toCardView>) {
  if (card.image || card.post) return [];
  if (card.kind === "Note") return readingParagraphs(card.title, detail.body, { markdown: true });
  if (card.kind === "Article")
    return readingParagraphs(
      card.title,
      text(detail.metadata.extractedText) || text(detail.metadata.text) || text(detail.description),
    );
  if (card.kind === "File") return readingParagraphs(card.title, text(detail.description));
  return [];
}

/** The card's view of an item, plus what only the item view shows. */
export function describeItem(detail: ItemRecord) {
  const card = toCardView(cardFromDetail(detail));
  const width = positive(detail.metadata.mediaWidth);
  const height = positive(detail.metadata.mediaHeight);
  return {
    ...card,
    description: card.kind === "Image" || card.kind === "PDF" ? infoText(detail) : card.description,
    /** The full-size file: the original image, the PDF, a local video. */
    file:
      card.kind === "Image" || card.kind === "PDF" || card.kind === "Video"
        ? assetUrl(detail.localAssetPath)
        : undefined,
    hasFile: Boolean(detail.localAssetPath),
    size: width && height ? { width, height } : undefined,
    palette: detail.palette ?? [],
    ocrText: detail.ocrText.trim(),
    xPostId: card.isXPost ? xPostId(detail.metadata.social) : undefined,
    // Rebuilt from the video id alone, so no other part of the saved URL reaches the frame.
    video: card.isVideoLink ? (videoLinkFromSourceUrl(detail.sourceUrl) ?? undefined) : undefined,
    /** Paragraphs the stage sets as a page in place of the card's artwork; empty for the rest. */
    reading: readingText(detail, card),
  };
}

export type DescribedItem = ReturnType<typeof describeItem>;
