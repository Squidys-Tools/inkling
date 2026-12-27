import type { Job } from "inkling-library-core";
import { describe, expect, it } from "bun:test";
import { summarizeJobs, withJobs } from "./processing.ts";

const job = (fields: Partial<Job> & Pick<Job, "id" | "kind" | "status" | "createdAt">): Job => ({
  itemId: "item",
  retryCount: 0,
  maxRetries: 3,
  errorMessage: null,
  startedAt: null,
  completedAt: null,
  progressCurrent: 0,
  progressTotal: null,
  progressMessage: null,
  ...fields,
});

describe("job summaries", () => {
  it("hides a failure that a newer job of the same kind replaced", () => {
    const summary = summarizeJobs([
      job({ id: "1", kind: "ocr", status: "failed", createdAt: 1, errorMessage: "broken" }),
      job({ id: "2", kind: "ocr", status: "completed", createdAt: 2 }),
    ]);
    expect(summary).toBeNull();
  });

  it("reports what is running and the newest failure of another kind", () => {
    const summary = summarizeJobs([
      job({ id: "1", kind: "thumbnail", status: "failed", createdAt: 1, errorMessage: "broken" }),
      job({
        id: "2",
        kind: "ocr",
        status: "processing",
        createdAt: 2,
        progressCurrent: 1,
        progressTotal: 3,
        progressMessage: "Reading page 1",
      }),
    ]);
    expect(summary).toEqual({
      active: true,
      backgroundOnly: false,
      message: "Reading page 1",
      progressCurrent: 1,
      progressTotal: 3,
      failedJob: { id: "1", message: "broken" },
      startedAt: 2,
    });
  });

  it("dates a summary by the oldest running job, or the failure when nothing runs", () => {
    const running = [
      job({ id: "1", kind: "thumbnail", status: "processing", createdAt: 5 }),
      job({ id: "2", kind: "ocr", status: "pending", createdAt: 3 }),
      job({ id: "3", kind: "embedding", status: "completed", createdAt: 1 }),
    ];
    expect(summarizeJobs(running)?.startedAt).toBe(3);
    const failed = [job({ id: "4", kind: "ocr", status: "failed", createdAt: 9 }), running[2]!];
    expect(summarizeJobs(failed)?.startedAt).toBe(9);
  });

  it("keeps an unchanged summary's object so its card does not re-render", () => {
    const running = [job({ id: "1", kind: "ocr", status: "pending", createdAt: 1, itemId: "a" })];
    const first = withJobs(new Map(), ["a"], running);
    expect(withJobs(first, ["a"], running)).toBe(first);
    expect(withJobs(first, ["a"], []).has("a")).toBe(false);
    const embeddings = [{ ...running[0]!, kind: "generate_embedding" }];
    const background = withJobs(first, ["a"], embeddings);
    expect(background).not.toBe(first);
    expect(background.get("a")?.backgroundOnly).toBe(true);
  });

  it("passes a retried job's new failure message through to the card", () => {
    const failed = (errorMessage: string) => [
      job({ id: "1", kind: "ocr", status: "failed", createdAt: 1, errorMessage }),
    ];
    const first = withJobs(new Map(), ["item"], failed("broken"));
    const second = withJobs(first, ["item"], failed("still broken"));
    expect(second).not.toBe(first);
    expect(second.get("item")?.failedJob?.message).toBe("still broken");
  });
});
