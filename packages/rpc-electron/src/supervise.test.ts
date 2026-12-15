import { expect, test } from "bun:test";
import { supervise, type SupervisedChild } from "./supervise.ts";

type FakeChild = SupervisedChild<never> & {
  killed: boolean;
  messages: unknown[];
  exit: (code: number) => void;
};

function fakeChild(): FakeChild {
  const exitListeners: ((code: number) => void)[] = [];
  const fake: FakeChild = {
    killed: false,
    messages: [],
    postMessage(message) {
      fake.messages.push(message);
    },
    on() {},
    once(event, listener) {
      if (event === "exit") exitListeners.push(listener);
    },
    kill() {
      fake.killed = true;
    },
    exit(code) {
      for (const listener of exitListeners) listener(code);
    },
  };
  return fake;
}

test("a force-killed process is never restarted", () => {
  const spawned: FakeChild[] = [];
  let restarts = 0;
  const child = supervise<never>({
    spawn: () => {
      const fake = fakeChild();
      spawned.push(fake);
      return fake;
    },
    onRestart: () => {
      restarts++;
    },
    onGiveUp: () => {},
  });

  child.kill();
  expect(spawned[0].killed).toBe(true);
  spawned[0].exit(1);
  expect([spawned.length, restarts]).toEqual([1, 0]);
});

test("a crash without a kill still restarts the process", () => {
  const spawned: FakeChild[] = [];
  let restarts = 0;
  supervise<never>({
    spawn: () => {
      const fake = fakeChild();
      spawned.push(fake);
      return fake;
    },
    onRestart: () => {
      restarts++;
    },
    onGiveUp: () => {},
  });

  spawned[0].exit(1);
  expect([spawned.length, restarts]).toEqual([2, 1]);
});
