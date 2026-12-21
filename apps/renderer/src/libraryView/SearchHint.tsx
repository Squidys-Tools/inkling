import { bindingLabel, bindingsFor } from "@inkling/contracts/shortcuts";
import { Kbd } from "@inkling/ui";
import { color, font, space, text } from "@inkling/ui/tokens.stylex";
import * as stylex from "@stylexjs/stylex";
import { createAtom, useSelector } from "@tanstack/react-store";
import { useEffect } from "react";
import { platform } from "../desktop.ts";
import { useSearch } from "../library/search.ts";

const storageKey = "search-hint-dismissed";
const searchKey = bindingsFor("search", platform)[0];

function storedDismissal() {
  try {
    return localStorage.getItem(storageKey) === "1";
  } catch {
    // Storage can be unavailable; the hint then shows until this session's first search.
    return false;
  }
}

const dismissed = createAtom(storedDismissal());

/** The first search the user runs, from anywhere, retires the hint for good. */
export function useRetireSearchHint() {
  const searched = useSearch((state) => state.ran !== "");
  useEffect(() => {
    if (!searched || dismissed.get()) return;
    dismissed.set(true);
    try {
      localStorage.setItem(storageKey, "1");
    } catch {
      // It stays retired for this session.
    }
  }, [searched]);
}

/** One line under the search pill until the user's first search: the only hint inkling gives. */
export function SearchHint() {
  const hidden = useSelector(dismissed);
  if (hidden || !searchKey) return null;
  return (
    <p {...stylex.props(styles.hint)}>
      <Kbd>{bindingLabel(searchKey, platform)}</Kbd>
      Describe something to find it
    </p>
  );
}

const styles = stylex.create({
  hint: {
    position: "absolute",
    top: "44px",
    left: "50%",
    transform: "translateX(-50%)",
    display: "flex",
    alignItems: "center",
    gap: space.s2,
    margin: 0,
    whiteSpace: "nowrap",
    fontFamily: font.body,
    fontSize: text.sm,
    color: color.inkSoft,
    pointerEvents: "none",
  },
});
