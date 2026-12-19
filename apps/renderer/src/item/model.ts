import type { ItemRecord } from "@inkling/contracts";
import { videoLinkFromSourceUrl } from "@inkling/ingestion/video-links";
import { assetUrl } from "../library/assets.ts";
import { cardFromDetail, toCardView } from "../library/cardModel.ts";
import { infoText } from "./infoText.ts";

const positive = (value: unknown) =>
  typeof value === "number" && Number.isFinite(value) && value > 0 ? value : undefined;

function xPostId(value: unknown) {
  if (!value || typeof value !== "object" || !("postId" in value)) return undefined;
  return typeof value.postId === "string" ? value.postId : undefined;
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
    imported: importedOf(detail.metadata.imported),
  };
}

export type DescribedItem = ReturnType<typeof describeItem>;
