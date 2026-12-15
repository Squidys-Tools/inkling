export type LaunchInvocation = {
  importInbox: boolean;
  captureLink: boolean;
  opensWindow: boolean;
};

/**
 * `--import-inbox` is work, not user-visible intent: it suppresses only the
 * ordinary window a bare launch would open. A capture link in the same argv is
 * still a user asking for inkling.
 */
export function classifyLaunchInvocation(argv: readonly string[]): LaunchInvocation {
  const importInbox = argv.includes("--import-inbox");
  const captureLink = argv.some((argument) => argument.startsWith("inkling:"));
  return { importInbox, captureLink, opensWindow: captureLink || !importInbox };
}
