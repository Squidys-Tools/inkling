import * as stylex from "@stylexjs/stylex";
import { ArrowRightIcon, Icon } from "inkling-ui/icons";

// Same arrow as the footer, mirrored about its centre for Previous.
export function Arrow({ previous = false }: { previous?: boolean }) {
  return (
    <Icon
      icon={ArrowRightIcon}
      size={18}
      strokeWidth={2.7}
      aria-hidden="true"
      {...stylex.props(previous && styles.previous)}
    />
  );
}

const styles = stylex.create({
  previous: { transform: "rotate(180deg)" },
});
