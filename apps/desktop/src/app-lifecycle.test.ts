import { expect, test } from "bun:test";
import {
  createAppLifecycle,
  initialLifecycle,
  transitionLifecycle,
  type LifecycleState,
} from "./app-lifecycle.ts";

const tick = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

type Deferred<T> = {
  promise: Promise<T>;
  resolve: (value: T | PromiseLike<T>) => void;
  reject: (reason?: unknown) => void;
};

test("the initial state makes background importing explicit", () => {
  expect(initialLifecycle({ background: true })).toEqual({
    mode: "background",
    phase: "importing",
    generation: 0,
  });
  expect(initialLifecycle({ background: false })).toEqual({ mode: "foreground" });
});

test("inbox and queue transitions require their generation", () => {
  const importing = initialLifecycle({ background: true });
  const waiting = transitionLifecycle(importing, { type: "inbox-import-finished", generation: 0 });
  expect(waiting).toEqual({ mode: "background", phase: "waiting-for-queue", generation: 0 });
  expect(transitionLifecycle(waiting, { type: "inbox-import-finished", generation: 1 })).toEqual(
    waiting,
  );
  expect(transitionLifecycle(waiting, { type: "job-queue-idle", generation: 1 })).toEqual(waiting);
  expect(transitionLifecycle(waiting, { type: "job-queue-idle", generation: 0 })).toEqual({
    mode: "background",
    phase: "quitting",
    generation: 0,
  });
});

test("another inbox import restarts background waiting, and user intent cancels it permanently", () => {
  const waiting = transitionLifecycle(initialLifecycle({ background: true }), {
    type: "inbox-import-finished",
    generation: 0,
  });
  expect(transitionLifecycle(waiting, { type: "inbox-import-requested" })).toEqual({
    mode: "background",
    phase: "importing",
    generation: 1,
  });
  expect(transitionLifecycle(waiting, { type: "user-window-requested" })).toEqual({
    mode: "foreground",
  });
  expect(transitionLifecycle({ mode: "foreground" }, { type: "inbox-import-requested" })).toEqual({
    mode: "foreground",
  });
});

test("once the normal quit path starts, later events do not reopen the lifecycle", () => {
  const quitting: LifecycleState = { mode: "background", phase: "quitting", generation: 0 };
  expect(transitionLifecycle(quitting, { type: "user-window-requested" })).toEqual(quitting);
  expect(transitionLifecycle(quitting, { type: "inbox-import-requested" })).toEqual(quitting);
});

test("a background lifecycle waits for the inbox import and then the job queue before quitting", async () => {
  const events: string[] = [];
  const inbox: Deferred<void>[] = [];
  const jobs: Deferred<void>[] = [];
  const lifecycle = createAppLifecycle({
    background: true,
    waitForInboxIdle: () => {
      events.push("inbox");
      const waiting = Promise.withResolvers<void>();
      inbox.push(waiting);
      return waiting.promise;
    },
    waitForJobsIdle: () => {
      events.push("jobs");
      const waiting = Promise.withResolvers<void>();
      jobs.push(waiting);
      return waiting.promise;
    },
    quit: () => events.push("quit"),
    retryDelayMillis: 0,
  });
  const done = lifecycle.start();
  expect(events).toEqual(["inbox"]);
  inbox[0].resolve();
  await tick();
  expect(events).toEqual(["inbox", "jobs"]);
  jobs[0].resolve();
  await done;
  expect(events).toEqual(["inbox", "jobs", "quit"]);
});

test("a foreground lifecycle imports without starting the automatic quit", async () => {
  const events: string[] = [];
  const lifecycle = createAppLifecycle({
    background: false,
    waitForInboxIdle: () => {
      events.push("inbox");
      return Promise.resolve();
    },
    waitForJobsIdle: () => {
      events.push("jobs");
      return Promise.resolve();
    },
    quit: () => events.push("quit"),
  });
  lifecycle.inboxImportRequested();
  await lifecycle.start();
  expect(events).toEqual([]);
  expect(lifecycle.state()).toEqual({ mode: "foreground" });
});

test("opening a user window while the queue wait is active cancels the automatic quit", async () => {
  const events: string[] = [];
  const inbox = Promise.withResolvers<void>();
  const jobs = Promise.withResolvers<void>();
  const lifecycle = createAppLifecycle({
    background: true,
    waitForInboxIdle: () => inbox.promise,
    waitForJobsIdle: () => {
      events.push("jobs");
      return jobs.promise;
    },
    quit: () => events.push("quit"),
  });
  const done = lifecycle.start();
  inbox.resolve();
  await tick();
  expect(events).toEqual(["jobs"]);
  lifecycle.userWindowRequested();
  jobs.resolve();
  await done;
  expect(events).toEqual(["jobs"]);
  expect(lifecycle.state()).toEqual({ mode: "foreground" });
});

test("an import delivered during the queue wait is imported before quitting", async () => {
  const events: string[] = [];
  const inbox: Deferred<void>[] = [];
  const jobs: Deferred<void>[] = [];
  const lifecycle = createAppLifecycle({
    background: true,
    waitForInboxIdle: () => {
      events.push("inbox");
      const waiting = Promise.withResolvers<void>();
      inbox.push(waiting);
      return waiting.promise;
    },
    waitForJobsIdle: () => {
      events.push("jobs");
      const waiting = Promise.withResolvers<void>();
      jobs.push(waiting);
      return waiting.promise;
    },
    quit: () => events.push("quit"),
  });
  const done = lifecycle.start();
  inbox[0].resolve();
  await tick();
  expect(events).toEqual(["inbox", "jobs"]);
  lifecycle.inboxImportRequested();
  jobs[0].resolve();
  await tick();
  expect(events).toEqual(["inbox", "jobs", "inbox"]);
  inbox[1].resolve();
  await tick();
  expect(events).toEqual(["inbox", "jobs", "inbox", "jobs"]);
  jobs[1].resolve();
  await done;
  expect(events).toEqual(["inbox", "jobs", "inbox", "jobs", "quit"]);
});
