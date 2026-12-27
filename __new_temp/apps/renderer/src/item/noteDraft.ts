/**
 * The note field's text against the library's. `saved` is what the library holds as far as the
 * field knows, null when a save failed; `awaiting` is the newest save whose read-back has not come
 * back yet. A read that predates it would put words the user already replaced back in the field.
 */
export type NoteDraft = { text: string; saved: string | null; awaiting: string | null };

export const noteDraft = (note: string): NoteDraft => ({ text: note, saved: note, awaiting: null });

/** The library's note, read again. The field takes it only while the user is not writing. */
export function receiveNote(draft: NoteDraft, note: string, editing: boolean): NoteDraft {
  if (draft.awaiting !== null)
    return note === draft.awaiting ? { ...draft, awaiting: null } : draft;
  if (editing || draft.text !== draft.saved) return draft;
  return note === draft.text ? draft : noteDraft(note);
}

/** The text to save now, if the library does not hold it already. */
export function startSave(draft: NoteDraft): [NoteDraft, string | null] {
  if (draft.text === draft.saved) return [draft, null];
  return [{ ...draft, saved: draft.text, awaiting: draft.text }, draft.text];
}

/** A save that failed leaves the text unsaved, so the next pause or blur tries again. */
export const failSave = (draft: NoteDraft, value: string): NoteDraft =>
  draft.awaiting === value ? { ...draft, saved: null, awaiting: null } : draft;
