import { expect, test } from "bun:test";
import type { Port } from "@inkling/rpc-electron/server";
import { createIdleWorker } from "./idle-worker.ts";

function setup() {
  let time = 0;
  let away = true;
  let recycled = 0;
  let jobsIdle = Promise.resolve();
  const sent: unknown[] = [];
  const port = {
    postMessage: (message: unknown) => void sent.push(message),
    on: () => {},
    off: () => {},
    start: () => {},
    close: () => {},
  } as Port;
  const idle = createIdleWorker({
    away: () => away,
    waitForIdleJobs: () => jobsIdle,
    recycle: () => {
      recycled += 1;
    },
    idleMillis: 100,
    now: () => time,
  });
  return {
    idle,
    watched: idle.watch(port),
    sent,
    recycled: () => recycled,
    pass: (millis: number) => (time += millis),
    open: () => (away = false),
    hold() {
      const jobs = Promise.withResolvers<void>();
      jobsIdle = jobs.promise;
      return jobs.resolve;
    },
  };
}

test("a worker that worked is recycled once, after it has been quiet with no app", async () => {
  const worker = setup();
  await worker.idle.check();
  worker.watched.postMessage([0, { _tag: "Request" }]);
  worker.pass(99);
  await worker.idle.check();
  expect(worker.recycled()).toBe(0);
  worker.pass(1);
  await worker.idle.check();
  await worker.idle.check();
  expect(worker.recycled()).toBe(1);
  expect(worker.sent).toEqual([[0, { _tag: "Request" }]]);
});

test("an open app keeps its warm worker", async () => {
  const worker = setup();
  worker.watched.postMessage([0, {}]);
  worker.open();
  worker.pass(1_000);
  await worker.idle.check();
  expect(worker.recycled()).toBe(0);
});

test("a job still running keeps its worker, and so does work that arrives while asking", async () => {
  const worker = setup();
  worker.watched.postMessage([0, {}]);
  worker.pass(100);
  const finishJobs = worker.hold();
  const checked = worker.idle.check();
  expect(worker.recycled()).toBe(0);
  worker.watched.postMessage([0, {}]);
  finishJobs();
  await checked;
  expect(worker.recycled()).toBe(0);
});
