// `INKLING_LAUNCH_TIMING=1` prints each launch step on stderr, in ms since the app started, to
// find what holds a slow launch on a machine the benchmarks cannot reach.
const enabled = Boolean(process.env.INKLING_LAUNCH_TIMING);
// Main records when it started; the library and worker processes inherit it, so their lines
// count from the same moment. Main always sets it: a relaunched app inherits the old value.
if (enabled && (process as { type?: string }).type === "browser")
  process.env.INKLING_LAUNCH_STARTED = String(Math.round(performance.timeOrigin));
const startedAt = Number(process.env.INKLING_LAUNCH_STARTED);

export function launchStep(step: string) {
  if (enabled) console.error(`inkling launch: ${step} at ${Date.now() - startedAt} ms`);
}
