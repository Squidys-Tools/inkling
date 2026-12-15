/**
 * Stops the capture companion before the verified installer handoff. A successful
 * handoff owns what happens next (restart, quit-install, or installer failure while
 * inkling is already leaving); failure before the handoff completes restores the
 * user's enabled companion state.
 */
export async function installWithCompanionStopped<T>({
  stopCompanion,
  install,
  restoreCompanion,
}: {
  stopCompanion: () => Promise<void>;
  install: () => Promise<T>;
  restoreCompanion: () => Promise<void>;
}): Promise<T> {
  try {
    await stopCompanion();
    return await install();
  } catch (error) {
    // The install failure remains authoritative; the app adapter logs a restore failure.
    await restoreCompanion().catch(() => {});
    throw error;
  }
}
