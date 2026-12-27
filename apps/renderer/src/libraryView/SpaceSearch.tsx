import type { Space } from "inkling-library-core";
import { smartSpaceSubjects } from "inkling-library-core/web/photo-subjects";
import { Glass } from "inkling-ui";
import { EditIcon, Icon, SearchIcon } from "inkling-ui/icons";
import * as stylex from "@stylexjs/stylex";
import { useRef, useState } from "react";
import { cardColor, color, font, radius, text } from "inkling-ui/tokens.stylex";
import { reloadSpaceScopes } from "../library/cards.ts";
import { changeSpaceSearch } from "../library/spaces.ts";

/** What a Smart Space with no search text of its own collects, said plainly, not as a search. */
function implicitMatch(space: Space) {
  if (smartSpaceSubjects(space)) return `Matches pictures of “${space.name}”`;
  const kind = space.query.kind?.trim();
  if (kind) return `Matches every ${kind}`;
  return "Matches everything you save";
}

/**
 * Under the bar in a Smart Space: the search it runs, edited in place. Enter or leaving the
 * field saves, Escape cancels, and an emptied field keeps the saved search. A Space with no
 * search text says what it matches instead, beside a way to add one.
 */
export function SpaceSearch({ space, count }: { space: Space; count: number | null }) {
  const [draft, setDraft] = useState<string | null>(null);
  // The field fires blur as it unmounts, so only the first of Enter, Escape or blur settles it.
  const editing = useRef(false);
  const refocus = useRef(false);
  const text = space.query.text?.trim() ?? "";

  const start = () => {
    editing.current = true;
    setDraft(text);
  };
  const finish = async (save: boolean) => {
    if (!editing.current || draft === null) return;
    editing.current = false;
    setDraft(null);
    if (!save) return;
    if (!(await changeSpaceSearch(space, draft))) {
      // A failed save reopens the field with what was typed, so nothing is lost.
      editing.current = true;
      setDraft(draft);
      return;
    }
    // The store already holds the new search, so the library's change notice sees nothing new.
    reloadSpaceScopes((spaceId) => (spaceId === space.id ? "stale" : null));
  };
  // Enter and Escape remove the field under the keyboard, so focus returns to what opened it.
  const returnFocus = (node: HTMLButtonElement | null) => {
    if (!node || !refocus.current) return;
    refocus.current = false;
    node.focus({ preventScroll: true });
  };

  let shown;
  if (draft !== null)
    shown = (
      <Glass style={[styles.chip, styles.chipEditing]}>
        <Icon icon={SearchIcon} size={13} />
        <input
          // oxlint-disable-next-line jsx-a11y/no-autofocus -- The field appears because the user asked to edit the search; typing goes straight into it.
          autoFocus
          data-control="space-search"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onFocus={(event) => event.currentTarget.select()}
          onBlur={() => void finish(true)}
          onKeyDown={(event) => {
            event.stopPropagation();
            if (event.key !== "Enter" && event.key !== "Escape") return;
            event.preventDefault();
            refocus.current = true;
            void finish(event.key === "Enter");
          }}
          placeholder={text ? undefined : "Search to save"}
          aria-label={`Search for ${space.name}`}
          spellCheck={false}
          autoComplete="off"
          maxLength={512}
          {...stylex.props(styles.input)}
        />
        <kbd {...stylex.props(styles.hint)}>enter to save · esc to cancel</kbd>
      </Glass>
    );
  else if (text)
    shown = (
      <Glass style={styles.chip}>
        <button
          ref={returnFocus}
          type="button"
          data-control="edit-space-search"
          aria-label={`Edit the search for ${space.name}`}
          onClick={start}
          {...stylex.props(styles.pill)}
        >
          <Icon icon={SearchIcon} size={13} />
          <span {...stylex.props(styles.text)}>{text}</span>
          <span {...stylex.props(styles.edit)}>
            <Icon icon={EditIcon} size={13} />
            Edit
          </span>
        </button>
      </Glass>
    );
  else
    shown = (
      <div {...stylex.props(styles.implicit)}>
        <span {...stylex.props(styles.implicitText)}>{implicitMatch(space)}</span>
        <button
          ref={returnFocus}
          type="button"
          data-control="edit-space-search"
          aria-label={`Add a search to ${space.name}`}
          onClick={start}
          {...stylex.props(styles.add)}
        >
          <Icon icon={SearchIcon} size={13} />
          Add a search
        </button>
      </div>
    );

  return (
    <div {...stylex.props(styles.row)}>
      {shown}
      {/* Kept while editing, so the row does not shift as the field opens and closes. */}
      {count !== null && (
        <span {...stylex.props(styles.count)}>
          {count.toLocaleString()} {count === 1 ? "match" : "matches"}
        </span>
      )}
    </div>
  );
}

const styles = stylex.create({
  row: {
    position: "absolute",
    top: "88px",
    left: "14px",
    right: "14px",
    zIndex: 2,
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: "12px",
    height: "44px",
    paddingBottom: "6px",
    pointerEvents: "none",
  },
  chip: {
    display: "flex",
    alignItems: "center",
    gap: "7px",
    minWidth: 0,
    maxWidth: "min(560px, 100%)",
    height: "30px",
    paddingLeft: "10px",
    paddingRight: "12px",
    borderRadius: radius.round,
    color: color.muted,
    pointerEvents: "auto",
  },
  chipEditing: { flexGrow: 1 },
  pill: {
    display: "flex",
    alignItems: "center",
    gap: "7px",
    minWidth: 0,
    height: "100%",
    padding: 0,
    borderWidth: 0,
    backgroundColor: "transparent",
    color: { default: color.muted, ":hover": color.ink },
    cursor: "text",
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "4px",
  },
  text: {
    minWidth: 0,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    fontFamily: font.body,
    fontSize: text.md,
    lineHeight: "16px",
    fontWeight: 500,
    color: color.ink,
  },
  edit: {
    display: "flex",
    flexShrink: 0,
    alignItems: "center",
    gap: "4px",
    marginLeft: "3px",
    paddingLeft: "9px",
    borderLeftWidth: 1,
    borderLeftStyle: "solid",
    borderLeftColor: color.border,
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: "16px",
    color: "inherit",
  },
  implicit: {
    display: "flex",
    alignItems: "center",
    gap: "12px",
    minWidth: 0,
    paddingLeft: "4px",
    fontFamily: font.body,
    fontSize: text.md,
    lineHeight: "16px",
  },
  implicitText: {
    minWidth: 0,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    color: color.muted,
  },
  add: {
    display: "flex",
    flexShrink: 0,
    alignItems: "center",
    gap: "6px",
    padding: 0,
    borderWidth: 0,
    backgroundColor: "transparent",
    fontFamily: font.body,
    fontSize: text.sm,
    color: { default: color.accent, ":hover": cardColor.stampInk },
    cursor: "pointer",
    pointerEvents: "auto",
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "2px",
  },
  input: {
    flexGrow: 1,
    minWidth: 0,
    padding: 0,
    borderWidth: 0,
    backgroundColor: "transparent",
    color: color.ink,
    fontFamily: font.body,
    fontSize: text.md,
    fontWeight: 500,
    outline: "none",
    "::placeholder": { color: color.faint, fontWeight: 400 },
  },
  hint: {
    flexShrink: 0,
    fontFamily: font.mono,
    fontSize: "10px",
    lineHeight: "12px",
    whiteSpace: "nowrap",
    color: color.muted,
    display: { default: "inline", "@media (max-width: 780px)": "none" },
  },
  count: {
    flexShrink: 0,
    fontFamily: font.mono,
    fontSize: text.sm,
    lineHeight: "16px",
    whiteSpace: "nowrap",
    color: color.muted,
  },
});
