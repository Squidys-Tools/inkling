import { expect, test } from "bun:test";
import { saveQuickCapture, snapshotClipboard } from "./quick-capture-save.ts";

function fakeLibrary() {
  const calls: [string, unknown][] = [];
  const saved = (name: string) => async (input: unknown) => {
    calls.push([name, input]);
    return { id: "item-1", existing: false };
  };
  return {
    calls,
    library: {
      captureUrl: saved("captureUrl"),
      createNote: saved("createNote"),
      saveFile: saved("saveFile"),
    },
  };
}

const picture = (bytes = new Uint8Array([137, 80, 78, 71])) => ({
  png: () => bytes,
  thumbnail: () => "data:image/png;base64,iVBORw==",
});

test("the panel gets a summary of the clipboard, not its contents", () => {
  const long = `${"word ".repeat(400)}end`;
  const text = snapshotClipboard(long, picture());
  expect(text.clip.kind).toBe("text");
  expect(text.clip.kind === "text" && Array.from(text.clip.text).length).toBe(200);
  expect(text.snapshot).toEqual({ kind: "text", text: long });
  const image = snapshotClipboard("", picture());
  expect(image.clip).toEqual({ kind: "image", thumbnail: "data:image/png;base64,iVBORw==" });
  expect(snapshotClipboard("  ", null).clip).toEqual({ kind: "empty" });
});

test("a copied address saves as a link, with a scheme added to a bare domain", async () => {
  const { calls, library } = fakeLibrary();
  const { snapshot } = snapshotClipboard(" example.com/post \n", null);
  await saveQuickCapture(snapshot, "", library);
  expect(calls).toEqual([
    ["captureUrl", { sourceUrl: "https://example.com/post", captureSource: "quick capture" }],
  ]);
});

test("copied text keeps the person's words as its title and its own text untouched", async () => {
  const { calls, library } = fakeLibrary();
  const copied = "  A paragraph worth keeping.\n";
  await saveQuickCapture(snapshotClipboard(copied, null).snapshot, " for the essay ", library);
  await saveQuickCapture(snapshotClipboard(copied, null).snapshot, "  ", library);
  expect(calls).toEqual([
    [
      "createNote",
      { title: "for the essay", body: copied, metadata: { captureSource: "quick capture" } },
    ],
    [
      "createNote",
      { title: undefined, body: copied, metadata: { captureSource: "quick capture" } },
    ],
  ]);
});

test("an empty clipboard saves the note itself, and nothing without one", async () => {
  const { calls, library } = fakeLibrary();
  const { snapshot } = snapshotClipboard("", null);
  await expect(saveQuickCapture(snapshot, "   ", library)).rejects.toThrow("Write a note");
  await saveQuickCapture(snapshot, " call the framer ", library);
  expect(calls).toEqual([
    ["createNote", { body: "call the framer", metadata: { captureSource: "quick capture" } }],
  ]);
});

test("a copied picture saves as an image, within the file size limit", async () => {
  const { calls, library } = fakeLibrary();
  const bytes = new Uint8Array([137, 80, 78, 71]);
  await saveQuickCapture(snapshotClipboard("", picture(bytes)).snapshot, "ignored", library);
  expect(calls).toEqual([
    ["saveFile", { fileName: "Clipboard image.png", mimeType: "image/png", kind: "image", bytes }],
  ]);
  const huge = snapshotClipboard("", picture(new Uint8Array(50 * 1024 * 1024 + 1))).snapshot;
  await expect(saveQuickCapture(huge, "", library)).rejects.toThrow("50 MB");
  expect(calls).toHaveLength(1);
});
