import * as stylex from "@stylexjs/stylex";
import { useCallback, useEffect, useRef } from "react";
import { color, font, motion, radius, space, text } from "@inkling/ui/tokens.stylex";
import { failSave, noteDraft, receiveNote, startSave } from "./noteDraft.ts";

// Long enough that a save does not land mid-word, short enough that little waits on a close.
const idleSave = 800;

/**
 * The user's own words on an item, saved as typed: after a pause, on blur, and when the item
 * closes. The library stores them verbatim; nothing else writes here.
 */
export function NoteField({
  note,
  onSave,
}: {
  note: string;
  onSave: (note: string) => Promise<boolean>;
}) {
  const field = useRef<HTMLTextAreaElement>(null);
  const draft = useRef(noteDraft(note));
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const save = useRef(onSave);
  useEffect(() => {
    save.current = onSave;
  });

  const commit = useCallback(() => {
    clearTimeout(timer.current);
    const [next, value] = startSave(draft.current);
    draft.current = next;
    if (value === null) return;
    void save.current(value).then((saved) => {
      if (!saved) draft.current = failSave(draft.current, value);
    });
  }, []);

  // Uncontrolled, so a read-back that lands while the user writes cannot move the caret.
  useEffect(() => {
    const element = field.current;
    if (!element) return;
    draft.current = receiveNote(draft.current, note, document.activeElement === element);
    if (element.value !== draft.current.text) element.value = draft.current.text;
  }, [note]);

  // Closing the item mid-pause still saves what was typed.
  useEffect(() => commit, [commit]);

  return (
    <textarea
      ref={field}
      defaultValue={note}
      aria-label="Note"
      placeholder="Add a note…"
      rows={1}
      spellCheck
      data-control="item-note"
      onChange={(event) => {
        draft.current = { ...draft.current, text: event.currentTarget.value };
        clearTimeout(timer.current);
        timer.current = setTimeout(commit, idleSave);
      }}
      onBlur={commit}
      onKeyDown={(event) => {
        // The first Escape leaves the note, the next closes the item.
        if (event.key !== "Escape" || event.nativeEvent.isComposing) return;
        event.preventDefault();
        event.currentTarget.blur();
      }}
      {...stylex.props(styles.field)}
    />
  );
}

const styles = stylex.create({
  // The padding hangs into the gutter, so the words line up with the rest of the panel.
  field: {
    display: "block",
    boxSizing: "border-box",
    width: `calc(100% + 2 * ${space.s2})`,
    minHeight: "36px",
    maxHeight: "280px",
    marginInline: `calc(-1 * ${space.s2})`,
    paddingBlock: space.s2,
    paddingInline: space.s2,
    borderWidth: 0,
    borderRadius: radius.control,
    outline: { default: "none", ":focus-visible": `1px solid ${color.focusRing}` },
    outlineOffset: "-1px",
    resize: "none",
    fieldSizing: "content",
    backgroundColor: {
      default: "transparent",
      ":hover": color.overlayHover,
      ":focus": color.sunken,
    },
    fontFamily: font.body,
    fontSize: text.md,
    lineHeight: "20px",
    color: color.inkSoft,
    caretColor: color.accentStrong,
    overflowWrap: "anywhere",
    cursor: "text",
    transitionProperty: "background-color",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.standard,
    "::placeholder": { color: color.faint },
    "::selection": { backgroundColor: color.selection, color: color.inkStrong },
  },
});
