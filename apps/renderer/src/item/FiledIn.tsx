import type { Space } from "inkling-library-core";
import * as stylex from "@stylexjs/stylex";
import { color, font, text } from "inkling-ui/tokens.stylex";
import { SpaceSwatch } from "../shell/SpaceCover.tsx";

/** The Regular Spaces the item is filed in. */
export function FiledIn({ spaces }: { spaces: readonly Space[] }) {
  return (
    <p {...stylex.props(styles.spaces)}>
      <span {...stylex.props(styles.inLabel)}>In</span>
      {spaces.map((filed) => (
        <span key={filed.id} {...stylex.props(styles.space)}>
          <SpaceSwatch space={filed} />
          <span {...stylex.props(styles.name)}>{filed.name}</span>
        </span>
      ))}
    </p>
  );
}

const styles = stylex.create({
  spaces: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    gap: "4px 10px",
    margin: 0,
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: "16px",
    color: color.inkSoft,
  },
  inLabel: { color: color.muted },
  space: {
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    minWidth: 0,
    maxWidth: "100%",
  },
  name: { minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
});
