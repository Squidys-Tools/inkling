import * as stylex from "@stylexjs/stylex";
import { cardColor, color, font, text } from "@inkling/ui/tokens.stylex";

/** A small copy of the library's quote card face. */
export function QuoteArtwork({ text, attribution }: { text: string; attribution: string }) {
  return (
    <div {...stylex.props(styles.quote)}>
      <span {...stylex.props(styles.mark)}>“</span>
      <p {...stylex.props(styles.quoteText)}>{text}</p>
      <span {...stylex.props(styles.quoteRule)} />
      <span {...stylex.props(styles.attribution)}>{attribution}</span>
    </div>
  );
}

const styles = stylex.create({
  quote: {
    position: "absolute",
    inset: 0,
    display: "flex",
    flexDirection: "column",
    overflow: "hidden",
    padding: 16,
    backgroundColor: color.surface,
  },
  mark: {
    flexShrink: 0,
    height: 58,
    fontFamily: "Georgia, serif",
    fontSize: 110,
    lineHeight: "100px",
    color: cardColor.quoteMark,
  },
  quoteText: {
    margin: 0,
    display: "-webkit-box",
    WebkitBoxOrient: "vertical",
    WebkitLineClamp: 10,
    overflow: "hidden",
    overflowWrap: "break-word",
    fontFamily: font.display,
    fontSize: text.xl,
    lineHeight: "128%",
    letterSpacing: "-0.02em",
    color: cardColor.quoteText,
  },
  quoteRule: {
    flexShrink: 0,
    alignSelf: "flex-end",
    width: 120,
    height: 1,
    marginTop: "auto",
    backgroundColor: cardColor.quoteRule,
  },
  attribution: {
    flexShrink: 0,
    alignSelf: "flex-end",
    maxWidth: "100%",
    marginTop: 10,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    fontFamily: font.mono,
    fontSize: 10,
    lineHeight: "12px",
    color: cardColor.quoteKicker,
    opacity: 0.85,
  },
});
