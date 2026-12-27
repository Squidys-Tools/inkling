import { expect, test } from "bun:test";
import { Effect, Exit } from "effect";
import { makeWorkerHandlers } from "./handlers.ts";

test("the worker's shutdown waits for OCR and the text models, and a failed one does not fail it", async () => {
  let closed = 0;
  let modelsClosed = false;
  const exit = await Effect.runPromiseExit(
    Effect.scoped(
      makeWorkerHandlers({
        modelCacheDirectory: "unused",
        ocr: {
          recognize: async () => "",
          close: async () => {
            closed += 1;
            throw new Error("OCR worker shutdown timed out");
          },
        },
        embeddings: {
          embedText: Promise.reject,
          embedQuery: Promise.reject,
          embedImage: Promise.reject,
          close: async () => {
            await new Promise((resolve) => setTimeout(resolve, 20));
            modelsClosed = true;
          },
        },
      }),
    ),
  );
  expect([closed, modelsClosed]).toEqual([1, true]);
  expect(Exit.isSuccess(exit)).toBe(true);
});
