import { expect, test } from "bun:test";
import { createQuitDrain } from "./quit-drain.ts";

const flush = () => new Promise<void>((resolve) => setTimeout(resolve));
const until = async (ready: () => boolean) => {
  for (let attempt = 0; attempt < 20; attempt += 1) {
    if (ready()) return;
    await flush();
  }
  expect(ready()).toBe(true);
};

test("before-quit holds repeated attempts until cleanup resolves, then permits the final quit", async () => {
  const gate = Promise.withResolvers<void>();
  let drains = 0,
    quits = 0,
    prevented = 0;
  const hook = createQuitDrain(
    () => {
      drains++;
      return gate.promise;
    },
    () => {
      quits++;
    },
    () => {},
  );
  const event = {
    preventDefault: () => {
      prevented++;
    },
  };
  hook(event);
  hook(event);
  await Promise.resolve();
  expect([drains, quits, prevented]).toEqual([1, 0, 2]);
  gate.resolve();
  await new Promise((resolve) => setTimeout(resolve));
  expect(quits).toBe(1);
  hook(event);
  expect(prevented).toBe(2);
});

test("a cleanup failure does not exit and a later quit can retry", async () => {
  let calls = 0,
    errors = 0,
    quits = 0;
  const hook = createQuitDrain(
    async () => {
      if (!calls++) throw Error("cleanup");
    },
    () => {
      quits++;
    },
    () => {
      errors++;
    },
  );
  hook({ preventDefault() {} });
  await new Promise((resolve) => setTimeout(resolve));
  expect([errors, quits]).toEqual([1, 0]);
  hook({ preventDefault() {} });
  await new Promise((resolve) => setTimeout(resolve));
  expect([calls, quits]).toEqual([2, 1]);
});

test("a bounded recovery retries cleanup without another quit attempt, then exits after exhaustion", async () => {
  let calls = 0,
    errors = 0,
    quits = 0,
    exhausted = 0;
  const hook = createQuitDrain(
    async () => {
      calls++;
      throw Error(`cleanup ${calls}`);
    },
    () => {
      quits++;
    },
    () => {
      errors++;
    },
    () => ({
      retries: 1,
      retryDelayMillis: 0,
      attemptTimeoutMillis: 1_000,
      exhausted: () => {
        exhausted++;
      },
    }),
  );
  const event = { preventDefault() {} };
  hook(event);
  await until(() => errors === 1);
  hook(event);
  await until(() => exhausted === 1);
  expect([calls, errors, quits]).toEqual([2, 2, 0]);
  hook(event);
  await flush();
  expect(calls).toBe(2);
});

test("a bounded recovery retry can succeed and finish the original quit", async () => {
  let calls = 0,
    quits = 0,
    exhausted = 0;
  const hook = createQuitDrain(
    async () => {
      if (!calls++) throw Error("cleanup");
    },
    () => {
      quits++;
    },
    () => {},
    () => ({
      retries: 1,
      retryDelayMillis: 0,
      attemptTimeoutMillis: 1_000,
      exhausted: () => {
        exhausted++;
      },
    }),
  );
  hook({ preventDefault() {} });
  await until(() => quits === 1);
  expect([calls, exhausted]).toEqual([2, 0]);
});

test("a cleanup attempt that never finishes is bounded and is not retried over itself", async () => {
  let calls = 0,
    exhausted = 0;
  const hook = createQuitDrain(
    () => {
      calls++;
      return new Promise<void>(() => {});
    },
    () => {},
    () => {},
    () => ({
      retries: 2,
      retryDelayMillis: 0,
      attemptTimeoutMillis: 0,
      exhausted: () => {
        exhausted++;
      },
    }),
  );
  hook({ preventDefault() {} });
  await until(() => exhausted === 1);
  expect(calls).toBe(1);
});
