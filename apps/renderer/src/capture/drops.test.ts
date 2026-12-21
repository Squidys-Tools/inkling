import { expect, test } from "bun:test";
import { carriedItems, carryItems } from "../cards/itemDrag.ts";
import { watchDrops } from "./drops.ts";

function transfer(data: Record<string, string>) {
  const held = new Map(Object.entries(data));
  return {
    get types() {
      return [...held.keys()];
    },
    files: [],
    dropEffect: "none",
    getData: (type: string) => held.get(type) ?? "",
    setData: (type: string, value: string) => void held.set(type, value),
  };
}

test("a link dragged from inside the window is not saved when it lands on the library", () => {
  const target = new EventTarget();
  const saved: string[] = [];
  const hints: boolean[] = [];
  const stop = watchDrops(target, true, (dragging) => hints.push(dragging), {
    files: () => saved.push("files"),
    text: (text) => saved.push(text),
  });
  const send = (type: string, dataTransfer: ReturnType<typeof transfer>) =>
    target.dispatchEvent(Object.assign(new Event(type, { cancelable: true }), { dataTransfer }));

  const own = transfer({ "text/uri-list": "app://local/index.html#/" });
  for (const type of ["dragstart", "dragenter", "dragover", "drop"]) send(type, own);
  expect(saved).toEqual([]);
  expect(hints).not.toContain(true);
  expect(own.dropEffect).toBe("none");

  const outside = transfer({ "text/uri-list": "# a comment\nhttps://example.com/a\n" });
  for (const type of ["dragenter", "dragover", "drop"]) send(type, outside);
  expect(saved).toEqual(["https://example.com/a"]);
  expect(hints).toEqual([false, true, false]);
  expect(outside.dropEffect).toBe("copy");

  stop();
  send("drop", transfer({ "text/plain": "https://example.com/b" }));
  expect(saved).toHaveLength(1);
});

test("a card dragged out and back is never saved, and a drop a Space takes is left to it", () => {
  const target = new EventTarget();
  const saved: string[] = [];
  const hints: boolean[] = [];
  let spaceTakes = false;
  // Registered first, as a target inside the window answers before the window does.
  target.addEventListener("drop", (event) => spaceTakes && event.preventDefault());
  const stop = watchDrops(target, true, (dragging) => hints.push(dragging), {
    files: (files) => saved.push(...files.map((file) => file.name)),
    text: (text) => saved.push(text),
  });
  const files = () => ({
    types: ["Files"],
    files: [new File(["x"], "card.png")],
    dropEffect: "none",
    getData: () => "",
    setData: () => {},
  });
  const send = (type: string, dataTransfer?: ReturnType<typeof files>) =>
    target.dispatchEvent(Object.assign(new Event(type, { cancelable: true }), { dataTransfer }));

  // The system drag main starts comes back over the window as plain files.
  carryItems(["card"], target as Window);
  send("pointermove");
  expect(carriedItems()).toEqual(["card"]);
  const own = files();
  for (const type of ["dragenter", "dragover", "drop"]) send(type, own);
  expect(saved).toEqual([]);
  expect(hints).not.toContain(true);
  expect(own.dropEffect).toBe("none");
  expect(carriedItems()).toBeNull();

  // Dropped outside: the first pointer move after the drag was seen ends it.
  carryItems(["card"], target as Window);
  send("dragover", files());
  send("pointermove");
  expect(carriedItems()).toBeNull();

  spaceTakes = true;
  carryItems(["card"], target as Window);
  send("drop", files());
  spaceTakes = false;
  expect(saved).toEqual([]);

  for (const type of ["dragenter", "dragover", "drop"]) send(type, files());
  expect(saved).toEqual(["card.png"]);
  stop();
});
