import { bindingLabel, bindingsFor } from "@inkling/contracts/shortcuts";
import { Button, Kbd } from "@inkling/ui";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import * as stylex from "@stylexjs/stylex";
import { platform } from "../desktop.ts";
import { removeSamples, sampleSearches } from "../onboarding/samples.ts";

const quoted = sampleSearches.map((query) => `“${query}”`).join(" or ");
const searchKey = bindingsFor("search", platform)[0];

/**
 * Sits above Everything while any sample is left, with the one way to take them all out.
 * It carries the search hint too, so the library shows one instruction at a time.
 */
export function SamplesBanner() {
  return (
    <header {...stylex.props(styles.header)}>
      <div {...stylex.props(styles.strip)}>
        <p {...stylex.props(styles.note)}>
          These are samples.{" "}
          {searchKey && (
            <>
              Press <Kbd>{bindingLabel(searchKey, platform)}</Kbd> and try{" "}
            </>
          )}
          {searchKey ? quoted : `Search for ${quoted}`}.
        </p>
        <Button data-control="remove-samples" onClick={() => void removeSamples()}>
          Remove samples
        </Button>
      </div>
    </header>
  );
}

const styles = stylex.create({
  header: {
    display: "flex",
    alignItems: "flex-end",
    height: "100%",
    paddingBottom: space.s3,
    boxSizing: "border-box",
  },
  strip: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: space.s4,
    width: "100%",
    minWidth: 0,
    paddingBlock: space.s1,
    paddingLeft: space.s4,
    paddingRight: space.s1,
    borderRadius: radius.panel,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
  },
  note: {
    margin: 0,
    minWidth: 0,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    fontFamily: font.body,
    fontSize: text.md,
    color: color.inkSoft,
  },
});
