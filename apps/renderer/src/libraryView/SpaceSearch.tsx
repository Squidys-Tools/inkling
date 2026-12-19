import type { Space } from "@inkling/contracts";
import { smartSpaceSubjects } from "@inkling/ingestion/photo-subjects";
import { Glass } from "@inkling/ui";
import { EditIcon, Icon, SearchIcon } from "@inkling/ui/icons";
import * as stylex from "@stylexjs/stylex";
import { useRef, useState } from "react";
import { color, font, radius } from "@inkling/ui/tokens.stylex";
import { reloadSpaceScopes } from "../library/cards.ts";
import { changeSpaceSearch } from "../library/spaces.ts";

/** What a Smart Space collects when it has no search text of its own. */
function implicitSearch(space: Space) {
  if (smartSpaceSubjects(space)) return "Pictures its name describes";
  if (space.query.kind?.trim()) return `Every ${space.query.kind.trim()}`;
  return "Everything you save";
}

/**
 * Under the bar in a Smart Space: the search it runs, edited in place. Enter or leaving the
 * field saves, Escape cancels, and an emptied field keeps the saved search.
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

  return (
    <div {...stylex.props(styles.row)}>
      <Glass style={[styles.chip, draft !== null && styles.chipEditing]}>
        <Icon icon={SearchIcon} size={13} />
        {draft === null ? (
          <button
            ref={(node) => {
              // Enter and Escape remove the field under the keyboard, so focus returns here.
              if (!node || !refocus.current) return;
              refocus.current = false;
              node.focus({ preventScroll: true });
            }}
            type="button"
            data-control="edit-space-search"
            aria-label={`Edit the search for ${space.name}`}
            title="Edit search"
            onClick={start}
            {...stylex.props(styles.shown)}
          >
            <span {...stylex.props(styles.text, !text && styles.implicit)}>
              {text || implicitSearch(space)}
            </span>
            <span {...stylex.props(styles.edit)}>
              <Icon icon={EditIcon} size={12} />
            </span>
          </button>
        ) : (
          <>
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
          </>
        )}
      </Glass>
      {count !== null && draft === null && (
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
    paddingRight: "6px",
    borderRadius: radius.round,
    color: color.muted,
    pointerEvents: "auto",
  },
  chipEditing: { width: "min(560px, 100%)", paddingRight: "12px" },
  shown: {
    display: "flex",
    alignItems: "center",
    gap: "6px",
    minWidth: 0,
    padding: 0,
    borderWidth: 0,
    backgroundColor: "transparent",
    color: "inherit",
    cursor: "text",
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "3px",
  },
  text: {
    minWidth: 0,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    fontFamily: font.body,
    fontSize: "13px",
    lineHeight: "16px",
    fontWeight: 500,
    color: color.ink,
  },
  implicit: { fontWeight: 400, color: color.muted },
  edit: {
    display: "grid",
    placeItems: "center",
    width: "18px",
    height: "18px",
    borderRadius: radius.round,
    color: color.faint,
    opacity: { default: 0.7, ":hover": 1 },
  },
  input: {
    flexGrow: 1,
    minWidth: 0,
    padding: 0,
    borderWidth: 0,
    backgroundColor: "transparent",
    color: color.ink,
    fontFamily: font.body,
    fontSize: "13px",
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
    fontSize: "12px",
    lineHeight: "16px",
    whiteSpace: "nowrap",
    color: color.muted,
  },
});
