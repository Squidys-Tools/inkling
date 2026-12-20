import { BookOpenIcon, FileTextIcon, Icon } from "@inkling/ui/icons";
import type { Space } from "@inkling/contracts";
import * as stylex from "@stylexjs/stylex";
import { Button } from "@inkling/ui";
import { color, font, itemColor, motion, radius, space, text } from "@inkling/ui/tokens.stylex";
import { retryProcessing } from "../cards/cardActions.ts";
import { ProcessingRows } from "../cards/Processing.tsx";
import { quoteArtworkText } from "../cards/QuoteArtwork.tsx";
import { hostname } from "../library/assets.ts";
import { useProcessing } from "../library/jobs.ts";
import { ScrollArea } from "../reader/ScrollArea.tsx";
import { dayMonthYear } from "../format.ts";
import { FiledIn } from "./FiledIn.tsx";
import type { DescribedItem } from "./model.ts";
import { NoteField } from "./NoteField.tsx";
import { TitleField } from "./TitleField.tsx";

// A file saved from disk carries its MIME type where a page carries its site.
const mimeType = /^([a-z]+)\/(?:x-)?([a-z0-9.+-]+)$/iu;
// Subtypes whose raw names read badly as a format label.
const formatNames: Record<string, string> = {
  quicktime: "MOV",
  matroska: "MKV",
  msvideo: "AVI",
  "svg+xml": "SVG",
  mpeg: "MPEG",
  plain: "Plain",
  "vnd.openxmlformats-officedocument.wordprocessingml.document": "DOCX",
};
const kindNames: Record<string, string> = { application: "file", text: "text", font: "font" };

function fileType(value: string) {
  const match = mimeType.exec(value);
  if (!match) return null;
  const kind = match[1].toLowerCase();
  const subtype = match[2].toLowerCase();
  const format =
    formatNames[subtype] ?? subtype.replace(/^x-/u, "").split(/[.+]/u)[0].toUpperCase();
  if (subtype === "pdf") return "PDF document";
  return `${format} ${kindNames[kind] ?? kind}`;
}

function Detail({ label, value, mono }: { label: string; value: string; mono?: boolean }) {
  return (
    <div {...stylex.props(styles.detail)}>
      <dt {...stylex.props(styles.detailLabel)}>{label}</dt>
      <dd {...stylex.props(styles.detailValue, mono && styles.mono)}>{value}</dd>
    </div>
  );
}

const quoteOf = (item: DescribedItem) => (item.kind === "Quote" ? quoteArtworkText(item) : null);

/** The colors measured from the item's image; a quote shows none. */
export const paletteOf = (item: DescribedItem) => (quoteOf(item) ? [] : [...new Set(item.palette)]);

export function Palette({ swatches }: { swatches: readonly string[] }) {
  return (
    <div aria-hidden="true" {...stylex.props(styles.palette)}>
      {swatches.map((swatch) => (
        <span key={swatch} {...stylex.props(styles.swatch, styles.swatchColor(swatch))} />
      ))}
    </div>
  );
}

/** What opens the Info section: the quote itself, or the item's editable title. */
export function ItemHeading({
  item,
  onRename,
}: {
  item: DescribedItem;
  onRename: (title: string) => void;
}) {
  const quote = quoteOf(item);
  if (!quote) return <TitleField title={item.title} onRename={onRename} />;
  return (
    <div {...stylex.props(styles.heading)}>
      <blockquote {...stylex.props(styles.quote)}>
        “{quote.text.replace(/^["“]|["”]$/gu, "")}”
      </blockquote>
      {quote.attribution && <p {...stylex.props(styles.attribution)}>{quote.attribution}</p>}
    </div>
  );
}

/**
 * The Info section under its heading: the user's note, where the item came from, and what to do
 * with it. A note keeps its words in its body, so it has no note field.
 */
export function InfoPanel({
  item,
  filedIn,
  onSaveNote,
  onEditNote,
  onOpenPdf,
  onRead,
  onSearch,
}: {
  item: DescribedItem;
  filedIn: readonly Space[];
  onSaveNote: (note: string) => Promise<boolean>;
  onEditNote: () => void;
  onOpenPdf: () => void;
  onRead: () => void;
  /** Runs a search in the library, for a tag the item was imported with. */
  onSearch: (text: string) => void;
}) {
  const processing = useProcessing(item.id);
  const site = hostname(item.webUrl);
  const type = site ? null : fileType(item.source);
  const from = site ?? (type ? null : item.source);
  const quote = quoteOf(item);
  const canRead = item.hasArticleContent;
  const canOpenPdf = item.kind === "PDF" && Boolean(item.file);

  return (
    <>
      {item.kind !== "Note" && <NoteField note={item.note} onSave={onSaveNote} />}
      {/* A note's words, and those of an item the stage reads as a page, are on the stage. */}
      {item.kind !== "Note" && !quote && !item.reading && item.description && (
        <ScrollArea style={styles.extractedRoot} viewportStyle={styles.extractedViewport}>
          <p {...stylex.props(styles.extracted)}>{item.description}</p>
        </ScrollArea>
      )}
      {item.imported?.note && (
        <section aria-label="Imported note">
          <h3 {...stylex.props(styles.sectionTitle)}>Imported note</h3>
          <ScrollArea style={styles.extractedRoot} viewportStyle={styles.extractedViewport}>
            <p {...stylex.props(styles.extracted)}>{item.imported.note}</p>
          </ScrollArea>
        </section>
      )}
      {processing && (
        <ProcessingRows processing={processing} onPaper={false} onRetry={retryProcessing} />
      )}
      {filedIn.length > 0 && (
        <section aria-label="Piles and Trails">
          <FiledIn spaces={filedIn} />
        </section>
      )}
      <section>
        <h3 {...stylex.props(styles.sectionTitle)}>Details</h3>
        <dl {...stylex.props(styles.details)}>
          <Detail label="Saved" value={dayMonthYear(item.createdAt)} />
          {from && <Detail label="From" value={from} />}
          {type && <Detail label="Type" value={type} />}
          {item.imported && <Detail label="Imported from" value={item.imported.from} />}
          {item.imported && item.imported.folder.length > 0 && (
            <div {...stylex.props(styles.stacked)}>
              <dt {...stylex.props(styles.detailLabel)}>Folder</dt>
              <dd {...stylex.props(styles.stackedValue)}>{item.imported.folder.join(" › ")}</dd>
            </div>
          )}
          {item.imported && item.imported.tags.length > 0 && (
            <div {...stylex.props(styles.stacked)}>
              <dt {...stylex.props(styles.detailLabel)}>Tags</dt>
              <dd {...stylex.props(styles.stackedValue, styles.tags)}>
                {item.imported.tags.map((tag) => (
                  // oxlint-disable-next-line inkling/named-control -- the `search` command runs the same search.
                  <button
                    key={tag}
                    type="button"
                    title={`Search for “${tag}”`}
                    onClick={() => onSearch(tag)}
                    {...stylex.props(styles.tag)}
                  >
                    {tag}
                  </button>
                ))}
              </dd>
            </div>
          )}
          {item.size && (
            <Detail label="Size" value={`${item.size.width} × ${item.size.height}`} mono />
          )}
          {item.pdfPageCount && <Detail label="Pages" value={String(item.pdfPageCount)} mono />}
        </dl>
      </section>
      {(item.kind === "Note" || canOpenPdf || canRead) && (
        <div {...stylex.props(styles.actions)}>
          {item.kind === "Note" && (
            <Button variant="outline" data-control="edit-note" onClick={onEditNote}>
              Edit note
            </Button>
          )}
          {canOpenPdf && (
            <Button
              variant="outline"
              icon={<Icon icon={FileTextIcon} size={14} />}
              data-control="open-pdf"
              onClick={onOpenPdf}
            >
              Open PDF
            </Button>
          )}
          {canRead && (
            <Button
              variant="outline"
              icon={<Icon icon={BookOpenIcon} size={14} />}
              data-control="read"
              onClick={onRead}
            >
              Read
            </Button>
          )}
        </div>
      )}
    </>
  );
}

const styles = stylex.create({
  heading: { display: "flex", flexDirection: "column", gap: space.s5 },
  palette: { display: "flex", gap: "6px" },
  swatch: {
    flexShrink: 0,
    width: "22px",
    height: "22px",
    borderRadius: "6px",
    boxShadow: `inset 0 0 0 1px ${itemColor.swatchEdge}`,
  },
  // Palette entries are colors the library measured from the image.
  swatchColor: (value: string) => ({ backgroundColor: value }),
  quote: {
    marginTop: space.s4,
    marginBottom: space.s2,
    marginInline: 0,
    fontFamily: font.quote,
    fontSize: "22px",
    lineHeight: 1.35,
    fontStyle: "italic",
    color: color.ink,
    overflowWrap: "anywhere",
  },
  attribution: {
    margin: 0,
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: 1.5,
    color: color.muted,
  },
  // What the item itself says, as quieter prose under the user's note.
  extractedRoot: { height: "auto" },
  extractedViewport: { height: "auto", maxHeight: "262px" },
  extracted: {
    margin: 0,
    whiteSpace: "pre-wrap",
    userSelect: "text",
    fontSize: text.sm,
    lineHeight: "18px",
    color: color.muted,
    overflowWrap: "anywhere",
  },
  sectionTitle: {
    marginTop: 0,
    marginBottom: "9px",
    marginInline: 0,
    fontSize: text.xs,
    lineHeight: "14px",
    fontWeight: 500,
    letterSpacing: "0.08em",
    textTransform: "uppercase",
    color: color.muted,
  },
  details: { margin: 0, display: "flex", flexDirection: "column", gap: "9px", lineHeight: "16px" },
  detail: { display: "flex", justifyContent: "space-between", gap: space.s3 },
  detailLabel: { fontSize: text.md, color: color.muted },
  detailValue: {
    margin: 0,
    fontSize: text.md,
    textAlign: "right",
    color: color.inkSoft,
    overflowWrap: "anywhere",
  },
  mono: { fontFamily: font.mono, fontSize: text.sm },
  // A value that may run long sits on its own line under its label.
  stacked: { display: "flex", flexDirection: "column", gap: "6px" },
  stackedValue: {
    margin: 0,
    fontSize: text.md,
    lineHeight: "18px",
    color: color.inkSoft,
    overflowWrap: "anywhere",
  },
  tags: { display: "flex", flexWrap: "wrap", gap: "6px" },
  tag: {
    paddingInline: space.s2,
    paddingBlock: "2px",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    borderRadius: radius.round,
    backgroundColor: { default: "transparent", ":hover": color.hover },
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: "16px",
    color: { default: color.inkSoft, ":hover": color.ink },
    overflowWrap: "anywhere",
    textAlign: "left",
    cursor: "pointer",
    transitionProperty: "background-color, color",
    transitionDuration: motion.micro,
  },
  actions: { display: "flex", flexWrap: "wrap", gap: space.s2 },
});
