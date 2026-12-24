import * as stylex from "@stylexjs/stylex";
import { useState } from "react";
import { color, font, motion, radius, text } from "@inkling/ui/tokens.stylex";
import { captureFiles, captureText } from "../capture/capture.ts";

// The grid unmounts cells scrolled out of view, so the words wait here instead of in the cell.
let draft = "";

/** The first cell of Everything: type a note or paste a link, and Enter saves it. */
export function AddTile() {
  const [words, setWords] = useState(draft);
  const write = (value: string) => {
    draft = value;
    setWords(value);
  };
  const save = async () => {
    const value = words;
    if (!value.trim()) return;
    write("");
    // A failed save gives the words back, ahead of anything typed while it ran.
    if (!(await captureText(value, "add tile"))) write(draft ? `${value}\n${draft}` : value);
  };
  return (
    <div {...stylex.props(styles.cell)}>
      <label {...stylex.props(styles.tile)}>
        <textarea
          data-control="add-tile"
          value={words}
          aria-label="Add a note or a link"
          placeholder="Type a note, or paste a link…"
          spellCheck
          onChange={(event) => write(event.currentTarget.value)}
          onPaste={(event) => {
            // The window's paste capture skips text fields, so a pasted picture is saved here.
            // Office puts a picture beside copied text, so rich text wins; a file copied in
            // Finder or a Linux file manager also carries its name as plain text, so that alone doesn't.
            const data = event.clipboardData;
            const files = [...data.files];
            if (
              files.length === 0 ||
              (data.getData("text/plain").trim() && data.types.includes("text/html"))
            )
              return;
            event.preventDefault();
            captureFiles(files);
          }}
          onKeyDown={(event) => {
            if (event.key === "Escape") event.currentTarget.blur();
            if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
            event.preventDefault();
            void save();
          }}
          // Words left in the tile show from their first line.
          onBlur={(event) => {
            event.currentTarget.scrollTop = 0;
          }}
          {...stylex.props(styles.field)}
        />
        <span aria-hidden="true" {...stylex.props(styles.hint)}>
          {words.trim() ? "Enter saves · Shift+Enter new line" : "Or drop files anywhere"}
        </span>
      </label>
    </div>
  );
}

// The grid measures the cell and places the cards below it, so the cell keeps one height and
// the tile grows out over those cards, only while it is written in and past two lines.
const styles = stylex.create({
  // The tile's 84px and the same gap below as a card's cell.
  cell: { position: "relative", height: "96px" },
  tile: {
    position: "absolute",
    insetInline: 0,
    top: 0,
    boxSizing: "border-box",
    display: "flex",
    flexDirection: "column",
    minHeight: "84px",
    maxHeight: { default: "84px", ":focus-within": "320px" },
    paddingBlock: "10px",
    paddingInline: "12px",
    borderWidth: 1,
    borderStyle: { default: "dashed", ":focus-within": "solid" },
    borderColor: { default: color.border, ":hover": color.borderStrong },
    borderRadius: radius.card,
    backgroundColor: {
      default: "transparent",
      ":hover": color.overlayHover,
      // Opaque even while hovered: it can lie over a card.
      ":focus-within": { default: color.surface, ":hover": color.surface },
    },
    cursor: "text",
    transitionProperty: "background-color, border-color",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.enter,
  },
  field: {
    fieldSizing: "content",
    flexGrow: 1,
    minHeight: 0,
    margin: 0,
    padding: 0,
    resize: "none",
    borderWidth: 0,
    backgroundColor: "transparent",
    color: color.ink,
    fontFamily: font.display,
    fontSize: text.lg,
    lineHeight: 1.4,
    fontWeight: 500,
    letterSpacing: "-0.01em",
    outline: "none",
    // A narrow card cuts the prompt short instead of scrolling it, and words left in the tile
    // scroll only while it is written in.
    overflowY: { default: "hidden", ":focus": "auto" },
    "::placeholder": {
      color: color.muted,
      whiteSpace: "nowrap",
      overflow: "hidden",
      textOverflow: "ellipsis",
    },
  },
  hint: {
    flexShrink: 0,
    marginTop: "8px",
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    fontFamily: font.mono,
    fontSize: "10px",
    lineHeight: "12px",
    color: color.faint,
  },
});
