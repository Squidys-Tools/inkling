export type LifecycleState =
  | { mode: "foreground" }
  | {
      mode: "background";
      phase: "importing" | "waiting-for-queue" | "quitting";
      generation: number;
    };

export type LifecycleEvent =
  | { type: "user-window-requested" }
  | { type: "inbox-import-requested" }
  | { type: "inbox-import-finished"; generation: number }
  | { type: "job-queue-idle"; generation: number };

export function initialLifecycle({ background }: { background: boolean }): LifecycleState {
  return background
    ? { mode: "background", phase: "importing", generation: 0 }
    : { mode: "foreground" };
}

export function transitionLifecycle(state: LifecycleState, event: LifecycleEvent): LifecycleState {
  if (state.mode === "background" && state.phase === "quitting") return state;
  if (event.type === "user-window-requested" || state.mode === "foreground") {
    return { mode: "foreground" };
  }
  if (event.type === "inbox-import-requested") {
    return { mode: "background", phase: "importing", generation: state.generation + 1 };
  }
  if (event.generation !== state.generation) return state;
  if (event.type === "inbox-import-finished" && state.phase === "importing") {
    return { ...state, phase: "waiting-for-queue" };
  }
  if (event.type === "job-queue-idle" && state.phase === "waiting-for-queue") {
    return { ...state, phase: "quitting" };
  }
  return state;
}

/**
 * Drives the background lifecycle without making window policy its business:
 * foreground is absorbing, and background work must finish its latest inbox
 * generation before the persisted job queue may end the process.
 */
export function createAppLifecycle({
  background,
  waitForInboxIdle,
  waitForJobsIdle,
  quit,
  onError = () => {},
  retryDelayMillis = 1_000,
}: {
  background: boolean;
  waitForInboxIdle: () => Promise<void>;
  waitForJobsIdle: () => Promise<void>;
  quit: () => void;
  onError?: (error: unknown) => void;
  retryDelayMillis?: number;
}) {
  let state = initialLifecycle({ background });
  const apply = (event: LifecycleEvent) => {
    state = transitionLifecycle(state, event);
    return state;
  };
  const pause = (ms: number) =>
    new Promise<void>((resolve) => {
      const timer = setTimeout(resolve, ms);
      timer.unref?.();
    });
  const wait = async (waiting: () => Promise<void>) => {
    try {
      await waiting();
      return true;
    } catch (error) {
      onError(error);
      await pause(retryDelayMillis);
      return false;
    }
  };

  const run = async () => {
    while (state.mode === "background" && state.phase !== "quitting") {
      const { generation } = state;
      if (!(await wait(waitForInboxIdle))) continue;
      const imported = apply({ type: "inbox-import-finished", generation });
      if (imported.mode !== "background" || imported.phase !== "waiting-for-queue") continue;
      if (!(await wait(waitForJobsIdle))) continue;
      const idle = apply({ type: "job-queue-idle", generation });
      if (
        idle.mode === "background" &&
        idle.phase === "quitting" &&
        idle.generation === generation
      ) {
        quit();
        return;
      }
    }
  };

  let running: Promise<void> | undefined;
  return {
    state: () => state,
    start: () => (running ??= run()),
    userWindowRequested: () => apply({ type: "user-window-requested" }),
    inboxImportRequested: () => apply({ type: "inbox-import-requested" }),
  };
}
