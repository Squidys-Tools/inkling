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
    <label {...stylex.props(styles.note)}>
      <span {...stylex.props(styles.label)}>Note</span>
      <textarea
        ref={field}
        defaultValue={note}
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
    </label>
  );
}

const styles = stylex.create({
  note: { display: "flex", flexDirection: "column", gap: "9px" },
  label: {
    fontSize: text.xs,
    lineHeight: "14px",
    fontWeight: 500,
    letterSpacing: "0.08em",
    textTransform: "uppercase",
    color: color.muted,
  },
  // A field at rest, so it reads as the user's to write in; hover and focus only strengthen it.
  field: {
    display: "block",
    boxSizing: "border-box",
    width: "100%",
    minHeight: "40px",
    maxHeight: "280px",
    margin: 0,
    paddingBlock: "9px",
    paddingInline: space.s3,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: {
      default: color.border,
      ":hover": color.borderStrong,
      ":focus": color.focusRing,
    },
    borderRadius: radius.control,
    outline: "none",
    resize: "none",
    fieldSizing: "content",
    backgroundColor: { default: color.surface, ":focus": color.sunken },
    fontFamily: font.body,
    fontSize: text.md,
    lineHeight: "20px",
    color: color.ink,
    caretColor: color.accentStrong,
    overflowWrap: "anywhere",
    cursor: "text",
    transitionProperty: "border-color, background-color",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.standard,
    "::placeholder": { color: color.muted },
    "::selection": { backgroundColor: color.selection, color: color.inkStrong },
  },
});
