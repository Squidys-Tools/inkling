import { expect, test } from "bun:test";
import { listCardsResponseFromJson } from "./json.ts";

test("reads a ListCards answer from Connect's JSON encoding", () => {
  const res = listCardsResponseFromJson({
    cards: [
      {
        id: "a",
        kind: "Image",
        title: "Harbor",
        thumbnailPath: "assets/items/a/thumb.png",
        createdAt: "1798429517837",
        metadataJson: "{}",
        addedByANewerBackend: true,
      },
    ],
    next: "cursor-2",
    total: "1000",
  });
  expect(res.cards).toHaveLength(1);
  expect(res.cards[0]?.title).toBe("Harbor");
  expect(res.cards[0]?.createdAt).toBe(1798429517837n);
  expect(res.next).toBe("cursor-2");
  expect(res.total).toBe(1000n);
});
