/**
 * Stops the library service before the verified installer handoff, so no process of
 * the old version holds the library or its files. A successful handoff owns what
 * happens next (restart, quit-install, or installer failure while inkling is already
 * leaving); failure before the handoff completes starts the service again.
 */
export async function installWithServiceStopped<T>({
  stopService,
  install,
  restoreService,
}: {
  stopService: () => Promise<void>;
  install: () => Promise<T>;
  restoreService: () => Promise<void>;
}): Promise<T> {
  try {
    await stopService();
    return await install();
  } catch (error) {
    // The install failure remains authoritative; the app adapter logs a restore failure.
    await restoreService().catch(() => {});
    throw error;
  }
}
