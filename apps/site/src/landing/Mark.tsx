import * as stylex from "@stylexjs/stylex";
import { Icon, PlusIcon, XIcon } from "inkling-ui/icons";

// A text "+" or "×" sits off centre in a round button by an amount that changes with
// the font, so round buttons draw their mark as an icon centred in its own box.
export function Mark({ kind, size }: { kind: "plus" | "close"; size: number }) {
  return (
    <Icon
      icon={kind === "plus" ? PlusIcon : XIcon}
      size={size}
      strokeWidth={2.4}
      aria-hidden="true"
      {...stylex.props(styles.icon)}
    />
  );
}

const styles = stylex.create({
  icon: { display: "block" },
});
