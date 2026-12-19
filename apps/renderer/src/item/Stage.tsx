import * as stylex from "@stylexjs/stylex";
import { color, radius } from "@inkling/ui/tokens.stylex";
import { lazy, type ReactNode, Suspense } from "react";
import { BookStage } from "../cards/BookArtwork.tsx";
import { PostArtwork } from "../cards/PostArtwork.tsx";
import { QuoteArtwork } from "../cards/QuoteArtwork.tsx";
import { TypedArtworkFor } from "../cards/TypedArtwork.tsx";
import { useProcessing } from "../library/jobs.ts";
import type { DescribedItem } from "./model.ts";
import { VideoPlayer } from "./VideoPlayer.tsx";
import { XPostFrame } from "./XPostFrame.tsx";
import { ZoomableMedia } from "./ZoomableMedia.tsx";

// pdf.js and its worker load only when a PDF is opened.
const PdfViewer = lazy(() =>
  import("./PdfViewer.tsx").then((module) => ({ default: module.PdfViewer })),
);

/** Warms the PDF viewer's code while a PDF item is open, so Open PDF does not wait for it. */
export const preloadPdfViewer = () => void import("./PdfViewer.tsx");

function ArtBox({ children }: { children: ReactNode }) {
  return <div {...stylex.props(styles.artBox)}>{children}</div>;
}

/** The item's media on the dotted stage, drawn by kind. */
export function Stage({
  item,
  pdfOpen,
  onClosePdf,
  still = false,
}: {
  item: DescribedItem;
  pdfOpen: boolean;
  onClosePdf: () => void;
  /** Media at fit, without zoom controls. */
  still?: boolean;
}) {
  const processing = useProcessing(item.id);
  // flightMedia in flightGeometry.ts mirrors this branch order.
  if (pdfOpen && item.file)
    return (
      <Suspense fallback={null}>
        <PdfViewer url={item.file} title={item.title} onClose={onClosePdf} />
      </Suspense>
    );
  if (item.post && item.xPostId)
    return (
      <XPostFrame
        key={item.xPostId}
        postId={item.xPostId}
        fallback={<PostArtwork post={item.post} layout="stage" />}
      />
    );
  if (item.kind === "Video" && item.file && !item.video)
    return (
      <ZoomableMedia
        key={item.id}
        src={item.image}
        video={item.file}
        alt={item.title}
        still={still}
      />
    );
  if (item.kind === "Video")
    return (
      <ArtBox>
        <VideoPlayer key={item.id} item={item} />
      </ArtBox>
    );
  if (item.kind === "Quote")
    return (
      <ArtBox>
        <QuoteArtwork view={item} layout="fill" />
      </ArtBox>
    );
  if (item.kind === "Book") return <BookStage key={item.id} view={item} />;
  if (item.image && item.kind !== "PDF")
    return (
      <ZoomableMedia
        key={item.id}
        src={item.image}
        itemId={item.hasFile ? item.id : undefined}
        originalSrc={item.kind === "Image" ? item.file : undefined}
        alt={item.imageAlt || item.title}
        still={still}
      />
    );
  if (item.post) return <XPostFrame fallback={<PostArtwork post={item.post} layout="stage" />} />;
  return (
    <ArtBox>
      <TypedArtworkFor view={item} waiting={processing?.active} />
    </ArtBox>
  );
}

const styles = stylex.create({
  artBox: {
    position: "relative",
    width: "min(100%, 720px)",
    height: "min(100%, 520px)",
    overflow: "hidden",
    borderRadius: radius.tile,
    backgroundColor: color.surface,
  },
});
