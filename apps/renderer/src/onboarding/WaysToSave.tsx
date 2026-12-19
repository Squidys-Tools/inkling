import { bindingLabel } from "@inkling/contracts/shortcuts";
import { Kbd } from "@inkling/ui";
import { DownloadIcon, Icon, PlusIcon } from "@inkling/ui/icons";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import * as stylex from "@stylexjs/stylex";
import { platform } from "../desktop.ts";

const paste = bindingLabel({ key: "V", mod: true }, platform);

/** The three ways in, as the welcome and an empty library both say them. */
export function WaysToSave({ style }: { style?: stylex.StyleXStyles }) {
  return (
    <ul {...stylex.props(styles.list, style)}>
      <li {...stylex.props(styles.row)}>
        <span {...stylex.props(styles.key)}>
          <Kbd>{paste}</Kbd>
        </span>
        Paste a link, some text or a picture
      </li>
      <li {...stylex.props(styles.row)}>
        <span {...stylex.props(styles.key)}>
          <span {...stylex.props(styles.token)}>
            <Icon icon={DownloadIcon} size={12} />
            Drop
          </span>
        </span>
        Drag files or pictures onto the window
      </li>
      <li {...stylex.props(styles.row)}>
        <span {...stylex.props(styles.key)}>
          <span {...stylex.props(styles.token)}>
            <Icon icon={PlusIcon} size={12} />
            Add
          </span>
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
    fontSize: text.md,
    lineHeight: "20px",
    color: color.inkSoft,
  },
  row: { display: "flex", alignItems: "center", gap: space.s3 },
  // One column wide enough for the widest key, so the three sentences line up.
  key: { display: "inline-flex", flex: "none", width: "64px" },
  token: {
    display: "inline-flex",
    alignItems: "center",
    gap: space.s1,
    height: "20px",
    paddingInline: "6px",
    borderRadius: radius.control,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    backgroundColor: color.raised,
    color: color.muted,
    fontFamily: font.mono,
    fontSize: text.xs,
  },
});
