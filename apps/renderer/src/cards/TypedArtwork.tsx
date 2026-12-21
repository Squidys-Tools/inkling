import * as stylex from "@stylexjs/stylex";
import { cardColor, color, font, kindColor } from "@inkling/ui/tokens.stylex";
import { formatByteSize } from "../format.ts";
import {
  type CardView,
  fileExtensionLabel,
  type ItemKind,
  pdfPreviewTitle,
} from "../library/cardModel.ts";

/**
 * A card with no picture draws a sheet of paper in its kind's color: the kind and a footnote, the
 * title, then the item's own words, or its file's extension when it has none. A note's sheet has a
 * margin rule, a PDF's has pages stacked behind it and a corner folded, as a file's does.
 * On the item view's stage the sheet stands whole on the dots, with no ground or glow behind it.
 */
export function TypedArtwork({
  kind,
  title,
  excerpt,
  footnote,
  extension,
  pages = 0,
  layout = "card",
}: {
  kind: ItemKind;
  title: string;
  excerpt?: string;
  footnote?: string;
  extension?: string;
  pages?: number;
  layout?: "card" | "stage";
}) {
  const stage = layout === "stage";
  const stack = kind === "PDF" ? (pages > 9 ? 2 : pages === 1 ? 0 : 1) : 0;
  const folded = kind === "PDF" || kind === "File";
  return (
    <div {...stylex.props(styles.art, stage && styles.bare, tones[kind])} aria-hidden="true">
      {!stage && <span {...stylex.props(styles.glow)} />}
      {stack > 1 && (
        <span {...stylex.props(styles.sheet, styles.backFar, stage && styles.wholeBackFar)} />
      )}
      {stack > 0 && (
        <span {...stylex.props(styles.sheet, styles.back, stage && styles.wholeBack)} />
      )}
      <div
        {...stylex.props(styles.sheet, styles.front, stage && styles.whole, folded && styles.cut)}
      >
        {folded && <span {...stylex.props(styles.fold)} />}
        {kind === "Note" && <span {...stylex.props(styles.margin)} />}
        <div {...stylex.props(styles.head, folded && styles.clearFold)}>
          <span {...stylex.props(styles.label)}>
            <span {...stylex.props(styles.dot)} />
            <span {...stylex.props(styles.kind)}>{kind}</span>
          </span>
          {footnote && <span {...stylex.props(styles.footnote)}>{footnote}</span>}
        </div>
        <span {...stylex.props(styles.title, !excerpt && styles.titleAlone)}>{title}</span>
        {excerpt ? (
          <p {...stylex.props(styles.excerpt)}>{excerpt}</p>
        ) : (
          extension && <span {...stylex.props(styles.extension)}>.{extension}</span>
        )}
      </div>
    </div>
  );
}

const wordCount = (value: string) => {
  const words = value.replace(/\s+/gu, " ").trim();
  return words ? words.split(" ").length : 0;
};

/**
 * What a card with no picture says about itself: its title (a file's name without the
 * extension), its own words, a footnote of pages, words or size, and its file's extension.
 */
export function typedText(view: CardView, waiting?: boolean) {
  const words = view.kind === "Note" ? wordCount(view.description) : 0;
  const size = view.fileSizeBytes ? formatByteSize(view.fileSizeBytes) : undefined;
  // A web page's title is not a file name: "example.net" keeps its dot and draws no ".net".
  const fileName = view.kind === "PDF" || view.kind === "File" || view.hasLocalFile;
  return {
    title:
      view.noPreview && !waiting
        ? "No preview"
        : (fileName ? pdfPreviewTitle(view.title) : view.title) ||
          (view.kind === "PDF" ? "Document" : view.kind),
    excerpt: view.excerpt,
    footnote: view.pdfPageCount
      ? `${view.pdfPageCount} ${view.pdfPageCount === 1 ? "page" : "pages"}`
      : words > 0
        ? `${words} ${words === 1 ? "word" : "words"}`
        : size,
    extension: (fileName && fileExtensionLabel(view.title).toLowerCase()) || undefined,
  };
}

/** The art an item with no image draws where it fills a frame: by kind, for PDFs, notes, files and the rest. */
export function TypedArtworkFor({
  view,
  waiting,
  layout,
}: {
  view: CardView;
  /** Jobs are still running, so a missing thumbnail may yet arrive. */
  waiting?: boolean;
  layout?: "card" | "stage";
}) {
  return (
    <TypedArtwork
      kind={view.kind}
      {...typedText(view, waiting)}
      pages={view.pdfPageCount}
      layout={layout}
    />
  );
}

// Every length is a share of the card's shorter side, so one sheet fits the grid, the item view
// and the welcome's small cards alike.
const sheetTop = "17cqmin";
const stageTop = "9cqmin";
const stageFoot = "4cqmin";
const sheetInset = "max(9cqw, calc(50cqw - 40cqh))";
const fold = "clamp(12px, 9cqmin, 40px)";
const corner = "max(4px, 1.6cqmin)";

const tones = stylex.create({
  Article: { color: kindColor.article },
  Image: { color: kindColor.image },
  Note: { color: kindColor.note },
  PDF: { color: kindColor.pdf },
  Quote: { color: kindColor.quote },
  Video: { color: kindColor.video },
  Post: { color: kindColor.post },
  Book: { color: kindColor.book },
  File: { color: kindColor.file },
});

const styles = stylex.create({
  art: {
    position: "absolute",
    inset: 0,
    isolation: "isolate",
    overflow: "hidden",
    containerType: "size",
    backgroundColor: color.window,
    pointerEvents: "none",
  },
  bare: { backgroundColor: "transparent" },
  // With no glow above it, the sheet sits nearer the top, and it ends above the box's foot with
  // every corner rounded, so nothing reads as cut off. Pages behind it keep their steps.
  whole: { top: stageTop, bottom: stageFoot, borderRadius: corner },
  wholeBack: { top: `calc(${stageTop} - 3.5cqmin)`, bottom: stageFoot, borderRadius: corner },
  wholeBackFar: { top: `calc(${stageTop} - 7cqmin)`, bottom: stageFoot, borderRadius: corner },
  // The kind's color lights the ground behind the sheet, as a book's cover color does.
  glow: {
    position: "absolute",
    inset: 0,
    backgroundImage: "radial-gradient(120% 60% at 50% 0%, currentColor, transparent 72%)",
    opacity: 0.2,
  },
  sheet: {
    position: "absolute",
    top: sheetTop,
    bottom: "-8px",
    insetInline: sheetInset,
    borderRadius: `${corner} ${corner} 0 0`,
    boxShadow: `inset 0 1px 0 ${cardColor.paperEdge}, inset 0 0 0 1px ${cardColor.paperRim}`,
  },
  backFar: {
    top: `calc(${sheetTop} - 7cqmin)`,
    insetInline: `calc(${sheetInset} + 7cqmin)`,
    backgroundColor: cardColor.paperBackFar,
  },
  back: {
    top: `calc(${sheetTop} - 3.5cqmin)`,
    insetInline: `calc(${sheetInset} + 3.5cqmin)`,
    backgroundColor: cardColor.paperBack,
  },
  front: {
    display: "flex",
    flexDirection: "column",
    paddingTop: "6.5cqmin",
    paddingInline: "7cqmin",
    backgroundColor: cardColor.paper,
    backgroundImage: `linear-gradient(180deg, ${cardColor.paperLight}, transparent 40%)`,
    boxShadow: `inset 0 1px 0 ${cardColor.paperEdge}, inset 0 0 0 1px ${cardColor.paperRim}, 0 -6px 28px ${cardColor.paperShadow}`,
  },
  cut: {
    clipPath: `polygon(0 0, calc(100% - ${fold}) 0, 100% ${fold}, 100% 100%, 0 100%)`,
  },
  fold: {
    position: "absolute",
    top: 0,
    right: 0,
    width: fold,
    height: fold,
    borderBottomLeftRadius: corner,
    backgroundImage: `linear-gradient(to bottom left, transparent 50%, ${cardColor.paperFold} 50%)`,
  },
  // A note's margin rule, in its kind's color, with the words set to its right.
  margin: {
    position: "absolute",
    top: 0,
    bottom: 0,
    left: "4.5cqmin",
    width: "1px",
    backgroundColor: "currentColor",
    opacity: 0.3,
  },
  head: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: "3cqmin",
    minWidth: 0,
    fontFamily: font.mono,
    fontSize: "clamp(8px, 3.9cqmin, 12px)",
    lineHeight: 1.2,
    letterSpacing: "0.12em",
    textTransform: "uppercase",
    whiteSpace: "nowrap",
  },
  clearFold: { paddingRight: `calc(${fold} - 3cqmin)` },
  label: {
    display: "flex",
    alignItems: "center",
    gap: "0.7em",
    flexShrink: 0,
  },
  dot: {
    width: "0.62em",
    height: "0.62em",
    borderRadius: "50%",
    backgroundColor: "currentColor",
  },
  kind: { color: color.muted },
  footnote: {
    minWidth: 0,
    overflow: "hidden",
    textOverflow: "ellipsis",
    color: color.faint,
  },
  title: {
    marginTop: "5.5cqmin",
    flexShrink: 0,
    fontFamily: font.display,
    fontSize: "clamp(11px, 7.4cqmin, 30px)",
    lineHeight: 1.16,
    fontWeight: 600,
    letterSpacing: "-0.022em",
    color: color.inkStrong,
    overflowWrap: "anywhere",
    display: "-webkit-box",
    WebkitBoxOrient: "vertical",
    WebkitLineClamp: 3,
    overflow: "hidden",
  },
  titleAlone: {
    fontSize: "clamp(13px, 9.6cqmin, 38px)",
    lineHeight: 1.1,
    letterSpacing: "-0.03em",
    WebkitLineClamp: 4,
  },
  // The sheet runs off the card's foot, so its words fade out instead of ending on an ellipsis.
  excerpt: {
    flexGrow: 1,
    minHeight: 0,
    marginTop: "3.5cqmin",
    marginBottom: 0,
    overflow: "hidden",
    fontFamily: font.body,
    fontSize: "clamp(9px, 5cqmin, 17px)",
    lineHeight: 1.55,
    color: color.muted,
    overflowWrap: "anywhere",
    maskImage: `linear-gradient(180deg, ${color.window} 45%, transparent 92%)`,
  },
  extension: {
    marginTop: "auto",
    paddingBottom: "calc(8px + 8cqmin)",
    fontFamily: font.display,
    fontSize: "clamp(18px, 15cqmin, 64px)",
    lineHeight: 1,
    fontWeight: 600,
    letterSpacing: "-0.045em",
    color: "currentColor",
    whiteSpace: "nowrap",
    overflow: "hidden",
    textOverflow: "ellipsis",
  },
});
