export type QuitDrainRecovery = {
  /** Retries after a prompt rejection; a timeout is final because the first attempt may still be live. */
  retries: number;
  retryDelayMillis: number;
  attemptTimeoutMillis: number;
  exhausted: (error: unknown) => void;
};

const timeoutError = (ms: number) => new Error(`Quit cleanup did not finish within ${ms} ms.`);

/** Hold all quit attempts until asynchronous cleanup finishes, including repeated Cmd/Quit. */
export function createQuitDrain(
  drain: () => Promise<void>,
  quit: () => void,
  failed: (error: unknown) => void,
  recovery: () => QuitDrainRecovery | undefined = () => undefined,
) {
  let done = false;
  let terminal = false;
  let pending: Promise<void> | undefined;
  let retry: NodeJS.Timeout | undefined;
  let attempts = 0;

  const start = () => {
    attempts += 1;
    const policy = recovery();
    let timedOut = false;
    let timer: NodeJS.Timeout | undefined;
    const work = Promise.resolve().then(drain);
    const bounded = policy
      ? Promise.race([
          work,
          new Promise<void>((_resolve, reject) => {
            timer = setTimeout(() => {
              timedOut = true;
              reject(timeoutError(policy.attemptTimeoutMillis));
            }, policy.attemptTimeoutMillis);
          }),
        ])
      : work;
    pending = bounded.then(
      () => {
        if (timer) clearTimeout(timer);
        done = true;
        quit();
      },
      (error) => {
        if (timer) clearTimeout(timer);
        pending = undefined;
        failed(error);
        if (!policy) return;
        if (!timedOut && attempts <= policy.retries) {
          retry = setTimeout(() => {
            retry = undefined;
            if (!done && !terminal) start();
          }, policy.retryDelayMillis);
          return;
        }
        terminal = true;
        policy.exhausted(error);
      },
    );
  };

  return (event: { preventDefault: () => void }) => {
    if (done) return;
    event.preventDefault();
    if (terminal || pending || retry) return;
    start();
  };
}
