import { bindingLabel } from "@inkling/contracts/shortcuts";
import { Kbd } from "@inkling/ui";
import { DownloadIcon, Icon, PlusIcon } from "@inkling/ui/icons";
import { color, font, space, text } from "@inkling/ui/tokens.stylex";
import * as stylex from "@stylexjs/stylex";
import { platform } from "../desktop.ts";

const paste = bindingLabel({ key: "V", mod: true }, platform);

/** The three ways in, as the welcome and an empty library both say them. Only a real key is a keycap. */
export function WaysToSave({ style }: { style?: stylex.StyleXStyles }) {
  return (
    <ul {...stylex.props(styles.list, style)}>
      <li {...stylex.props(styles.row)}>
        <span {...stylex.props(styles.how)}>
          <Kbd>{paste}</Kbd>
        </span>
        Paste a link, some text or a picture
      </li>
      <li {...stylex.props(styles.row)}>
        <span {...stylex.props(styles.how)}>
          <Icon icon={DownloadIcon} size={14} />
          Drop
        </span>
        Drag files or pictures onto the window
      </li>
      <li {...stylex.props(styles.row)}>
        <span {...stylex.props(styles.how)}>
          <Icon icon={PlusIcon} size={14} />
          Add
        </span>
        Write a note or a quote, or pick a file
      </li>
    </ul>
  );
}

const styles = stylex.create({
  list: {
    display: "grid",
    gap: space.s3,
    margin: 0,
    padding: 0,
    listStyle: "none",
    fontFamily: font.body,
    fontSize: text.lg,
    lineHeight: "20px",
    color: color.inkSoft,
  },
  row: { display: "flex", alignItems: "center", gap: space.s3 },
  // One column wide enough for the widest way, so the three sentences line up.
  how: {
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    flex: "none",
    width: "64px",
    fontSize: text.md,
    fontWeight: 600,
    color: color.ink,
  },
});
