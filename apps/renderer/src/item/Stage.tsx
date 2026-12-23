import * as stylex from "@stylexjs/stylex";
import { Button } from "@inkling/ui";
import { color, font, itemColor, radius, space, text } from "@inkling/ui/tokens.stylex";
import { lazy, type ReactNode, Suspense } from "react";
import { BookStage } from "../cards/BookArtwork.tsx";
import { PostArtwork } from "../cards/PostArtwork.tsx";
import { QuoteArtwork } from "../cards/QuoteArtwork.tsx";
import { TypedArtworkFor } from "../cards/TypedArtwork.tsx";
import { hostname } from "../library/assets.ts";
import { useProcessing } from "../library/jobs.ts";
import { registerWritingFont } from "../reader/fonts.ts";
import { ScrollArea } from "../reader/ScrollArea.tsx";
import type { DescribedItem } from "./model.ts";
import type { ReadingBlock } from "./readingText.ts";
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
  onOpenFull,
  still = false,
}: {
  item: DescribedItem;
  pdfOpen: boolean;
  onClosePdf: () => void;
  /** Opens the whole of a text the reading page cut short: the note's page, or the reader. */
  onOpenFull?: () => void;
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
  if (item.reading) return <ReadingPage key={item.id} item={item} onOpenFull={onOpenFull} />;
  // Nothing to read either: the card's own sheet, standing whole at a card's shape.
  return (
    <div {...stylex.props(styles.sheetBox)}>
      <TypedArtworkFor view={item} waiting={processing?.active} layout="stage" />
    </div>
  );
}

/**
 * An item with words and no picture, set as a page of them that scrolls. The inspector carries
 * the title, so the page does not repeat it. A text cut short for length ends on a way to the rest.
 */
function ReadingPage({ item, onOpenFull }: { item: DescribedItem; onOpenFull?: () => void }) {
  if (!item.reading) return null;
  const site = item.kind === "Article" ? (hostname(item.webUrl) ?? item.source) : null;
  return (
    <div {...stylex.props(styles.place)}>
      <ScrollArea
        label={item.title}
        endFade={96}
        style={styles.sheet}
        viewportStyle={styles.viewport}
      >
        <div {...stylex.props(styles.words)}>
          {site && <p {...stylex.props(styles.source)}>{`${site} · Article`}</p>}
          {item.reading.blocks.map((block, index) => (
            // oxlint-disable-next-line react/no-array-index-key -- the blocks never reorder, and two may read the same.
            <Block key={index} block={block} />
          ))}
          {item.reading.truncated && onOpenFull && (
            <Button
              variant="outline"
              data-control="open-full-text"
              onClick={onOpenFull}
              style={styles.more}
            >
              {item.kind === "Note" ? "Open the full note" : "Read the full article"}
            </Button>
          )}
        </div>
      </ScrollArea>
    </div>
  );
}

function Block({ block }: { block: ReadingBlock }) {
  if (block.kind === "heading") return <h3 {...stylex.props(styles.heading)}>{block.text}</h3>;
  if (block.kind === "quote")
    return <blockquote {...stylex.props(styles.quote)}>{block.text}</blockquote>;
  if (block.kind === "code") return <pre {...stylex.props(styles.code)}>{block.text}</pre>;
  if (block.kind === "paragraph") return <p {...stylex.props(styles.paragraph)}>{block.text}</p>;
  const List = block.start === undefined ? "ul" : "ol";
  const tasks = block.items.some((item) => item.done !== undefined);
  return (
    <List start={block.start} {...stylex.props(styles.list, tasks && styles.taskList)}>
      {block.items.map((item, index) => (
        // oxlint-disable-next-line react/no-array-index-key -- the items never reorder, and two may read the same.
        <li key={index} {...stylex.props(styles.item, item.done !== undefined && styles.task)}>
          {item.done !== undefined && (
            <span aria-hidden="true" {...stylex.props(styles.box, item.done && styles.boxDone)}>
              {item.done ? "✓" : ""}
            </span>
          )}
          {item.done ? <s {...stylex.props(styles.done)}>{item.text}</s> : item.text}
        </li>
      ))}
    </List>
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
  sheetBox: {
    position: "relative",
    maxWidth: "100%",
    height: "min(100%, 520px)",
    aspectRatio: "4 / 5",
  },
  // Fills the stage's grid area so the sheet's height can be capped by it, and lifts a short
  // sheet a little above centre.
  place: {
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    width: "100%",
    height: "100%",
    minHeight: 0,
    paddingBottom: { default: "8vh", [narrow]: 0 },
    boxSizing: "border-box",
  },
  // As wide as its words, between a narrow page and a comfortable line.
  sheet: {
    height: "auto",
    maxHeight: "100%",
    width: "fit-content",
    minWidth: "min(360px, 100%)",
    maxWidth: "min(640px, 100%)",
    display: "flex",
    flexDirection: "column",
    borderRadius: radius.tile,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    backgroundColor: color.surface,
  },
  viewport: {
    height: "auto",
    minHeight: 0,
    flexShrink: 1,
    borderRadius: radius.tile,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "-2px",
  },
  words: {
    paddingBlock: { default: space.s10, [narrow]: space.s6 },
    paddingInline: { default: space.s12, [narrow]: space.s6 },
    fontFamily: font.writing,
    fontSize: text.xl,
    lineHeight: 1.65,
    // The regular face reads heavy as light ink on the dark sheet; the softer ink calms it.
    color: color.inkSoft,
    overflowWrap: "anywhere",
  },
  source: {
    marginTop: 0,
    marginBottom: space.s4,
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: 1.4,
    color: color.muted,
  },
  paragraph: { marginTop: 0, marginBottom: { default: "1em", ":last-child": 0 } },
  heading: {
    marginTop: { default: "1.4em", ":first-child": 0 },
    marginBottom: "0.5em",
    fontFamily: font.display,
    fontSize: "1.16em",
    fontWeight: 600,
    lineHeight: 1.3,
    letterSpacing: "-0.01em",
    color: color.inkStrong,
  },
  list: {
    marginTop: 0,
    marginBottom: { default: "1em", ":last-child": 0 },
    paddingLeft: "1.2em",
  },
  taskList: { paddingLeft: 0, listStyleType: "none" },
  item: { marginBlock: "4px" },
  task: { display: "flex", alignItems: "baseline", gap: space.s3 },
  box: {
    flexShrink: 0,
    display: "inline-grid",
    placeItems: "center",
    width: "0.8em",
    height: "0.8em",
    borderRadius: "3px",
    borderWidth: "1.5px",
    borderStyle: "solid",
    borderColor: color.muted,
    fontFamily: font.body,
    fontSize: "0.8em",
    lineHeight: 1,
    color: color.surface,
    transform: "translateY(0.08em)",
  },
  boxDone: { borderColor: color.accent, backgroundColor: color.accent },
  done: { color: color.muted },
  quote: {
    marginTop: 0,
    marginBottom: { default: "1em", ":last-child": 0 },
    marginInline: 0,
    paddingLeft: "13px",
    borderLeftWidth: 1,
    borderLeftStyle: "solid",
    borderLeftColor: itemColor.quoteRule,
    fontFamily: font.quote,
    fontStyle: "italic",
    fontSize: "0.85em",
    color: itemColor.quoteInk,
  },
  code: {
    marginTop: 0,
    marginBottom: { default: "1em", ":last-child": 0 },
    paddingBlock: "11px",
    paddingInline: "13px",
    whiteSpace: "pre-wrap",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    borderRadius: radius.control,
    backgroundColor: color.app,
    fontFamily: font.mono,
    fontSize: "0.75em",
    lineHeight: 1.55,
    color: color.inkSoft,
  },
  more: { marginTop: space.s6, fontFamily: font.body },
});
