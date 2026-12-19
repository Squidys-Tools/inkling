import * as stylex from "@stylexjs/stylex";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import { lazy, type ReactNode, Suspense, useLayoutEffect, useRef, useState } from "react";
import { BookStage } from "../cards/BookArtwork.tsx";
import { PostArtwork } from "../cards/PostArtwork.tsx";
import { QuoteArtwork } from "../cards/QuoteArtwork.tsx";
import { TypedArtworkFor } from "../cards/TypedArtwork.tsx";
import { useProcessing } from "../library/jobs.ts";
import { registerWritingFont } from "../reader/fonts.ts";
import type { DescribedItem } from "./model.ts";
import { VideoPlayer } from "./VideoPlayer.tsx";
import { XPostFrame } from "./XPostFrame.tsx";
import { ZoomableMedia } from "./ZoomableMedia.tsx";

// pdf.js and its worker load only when a PDF is opened.
const PdfViewer = lazy(() =>
  import("./PdfViewer.tsx").then((module) => ({ default: module.PdfViewer })),
);

// The reading page sets an item's words in the writing face.
registerWritingFont();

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
}: {
  item: DescribedItem;
  pdfOpen: boolean;
  onClosePdf: () => void;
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
    return <ZoomableMedia key={item.id} src={item.image} video={item.file} alt={item.title} />;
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
      />
    );
  if (item.post) return <XPostFrame fallback={<PostArtwork post={item.post} layout="stage" />} />;
  if (item.reading.length > 0) return <ReadingPage key={item.id} paragraphs={item.reading} />;
  // Nothing to read either: the card's own sheet, at a card's shape rather than the art box's.
  return (
    <div {...stylex.props(styles.artBox, styles.sheetBox)}>
      <TypedArtworkFor view={item} waiting={processing?.active} />
    </div>
  );
}

/**
 * An item with words and no picture, set as one page of them. The inspector carries the title,
 * so the page does not repeat it; words past the stage fade out instead of stopping at an edge.
 */
function ReadingPage({ paragraphs }: { paragraphs: readonly string[] }) {
  const page = useRef<HTMLDivElement>(null);
  const [clipped, setClipped] = useState(false);
  useLayoutEffect(() => {
    const node = page.current;
    if (!node) return;
    const observer = new ResizeObserver(() =>
      setClipped(node.scrollHeight > node.clientHeight + 1),
    );
    observer.observe(node);
    // An edited note can outgrow the page without the page changing size.
    if (node.firstElementChild) observer.observe(node.firstElementChild);
    return () => observer.disconnect();
  }, []);
  return (
    <div ref={page} {...stylex.props(styles.page, clipped && styles.clipped)}>
      <div>
        {paragraphs.map((paragraph, index) => (
          // oxlint-disable-next-line react/no-array-index-key -- the paragraphs never reorder, and two may read the same.
          <p key={index} {...stylex.props(styles.paragraph)}>
            {paragraph}
          </p>
        ))}
      </div>
    </div>
  );
}

// ItemView's narrow layout, where the stage sits above the inspector.
const narrow = "@media (max-width: 780px)";

const styles = stylex.create({
  artBox: {
    position: "relative",
    width: "min(100%, 720px)",
    height: "min(100%, 520px)",
    overflow: "hidden",
    borderRadius: radius.tile,
    backgroundColor: color.surface,
  },
  sheetBox: { width: "auto", maxWidth: "100%", height: "min(100%, 520px)", aspectRatio: "4 / 5" },
  page: {
    boxSizing: "border-box",
    width: "min(640px, 100%)",
    maxHeight: "100%",
    overflow: "hidden",
    paddingBlock: { default: space.s10, [narrow]: space.s6 },
    paddingInline: { default: space.s12, [narrow]: space.s6 },
    borderRadius: radius.tile,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    backgroundColor: color.surface,
  },
  clipped: {
    maskImage: "linear-gradient(to bottom, black calc(100% - 96px), transparent)",
  },
  paragraph: {
    marginTop: 0,
    marginBottom: { default: space.s4, ":last-child": 0 },
    fontFamily: font.writing,
    fontSize: text.xl,
    fontWeight: 400,
    lineHeight: 1.6,
    color: color.ink,
    overflowWrap: "anywhere",
  },
});
