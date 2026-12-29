import * as stylex from "@stylexjs/stylex";
import type { LibraryCard } from "inkling-library-core/models";
import { color, font, radius, space, text } from "inkling-ui/tokens.stylex";

/** What is about to be saved: its picture, its words and where it is from. */
export function Preview({ card }: { card: LibraryCard }) {
  // `pageChoices` only puts public web addresses here.
  const image = (card.metadata.imageUrls as string[] | undefined)?.[0];
  const quote = card.kind === "quote";
  return (
    <article {...stylex.props(styles.card)}>
      {image && <img src={image} alt="" {...stylex.props(styles.image)} />}
      <div {...stylex.props(styles.words)}>
        <p {...stylex.props(styles.title, quote && styles.quote)}>
          {quote ? `“${card.title}”` : card.title}
        </p>
        {card.description && <p {...stylex.props(styles.detail)}>{card.description}</p>}
        {card.sourceLabel && <p {...stylex.props(styles.source)}>{card.sourceLabel}</p>}
      </div>
    </article>
  );
}

const clamp = (lines: number) =>
  ({
    display: "-webkit-box",
    WebkitBoxOrient: "vertical",
    WebkitLineClamp: lines,
    overflow: "hidden",
    overflowWrap: "anywhere",
  }) as const;

const styles = stylex.create({
  card: {
    width: "100%",
    overflow: "hidden",
    borderRadius: radius.frame,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    backgroundColor: color.sunken,
  },
  image: { display: "block", width: "100%", maxHeight: "150px", objectFit: "cover" },
  words: { display: "flex", flexDirection: "column", gap: space.s1, padding: space.s4 },
  title: {
    ...clamp(3),
    margin: 0,
    color: color.inkStrong,
    fontSize: text.lg,
    lineHeight: 1.35,
  },
  quote: { ...clamp(6), fontFamily: font.display },
  detail: { ...clamp(2), margin: 0, color: color.muted, fontSize: text.sm, lineHeight: 1.45 },
  source: { ...clamp(1), margin: 0, color: color.muted, fontSize: text.sm },
});
