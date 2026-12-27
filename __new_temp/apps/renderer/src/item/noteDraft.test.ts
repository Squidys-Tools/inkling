import { expect, test } from "bun:test";
import { failSave, noteDraft, receiveNote, startSave } from "./noteDraft.ts";

const typed = (text: string) => (draft: ReturnType<typeof noteDraft>) => ({ ...draft, text });

test("a read-back from an earlier save never puts replaced words back in the note", () => {
  let draft = typed("ab")(noteDraft(""));
  let value: string | null;
  [draft, value] = startSave(draft);
  expect(value).toBe("ab");
  draft = typed("abc")(draft);
  [draft, value] = startSave(draft);
  expect(value).toBe("abc");

  // The first save's read-back lands after the user stopped writing.
  draft = receiveNote(draft, "ab", false);
  expect(draft.text).toBe("abc");
  draft = receiveNote(draft, "abc", false);
  expect(draft).toEqual(noteDraft("abc"));
  expect(startSave(draft)[1]).toBeNull();

  // A note written elsewhere shows once the user is not writing, and only then.
  expect(receiveNote(draft, "from an agent", true).text).toBe("abc");
  expect(receiveNote(draft, "from an agent", false)).toEqual(noteDraft("from an agent"));
});

test("a failed save keeps the words and tries again on the next save", () => {
  let draft = typed("kept")(noteDraft(""));
  let value: string | null;
  [draft, value] = startSave(draft);
  draft = failSave(draft, "kept");
  expect(receiveNote(draft, "", false).text).toBe("kept");
  [draft, value] = startSave(draft);
  expect(value).toBe("kept");

  // A failure behind a newer save leaves that save in charge.
  draft = typed("kept, then more")(draft);
  [draft] = startSave(draft);
  expect(failSave(draft, "kept")).toBe(draft);
});
