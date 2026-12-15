import { classifyLaunchInvocation } from "./launch-intent.ts";

export type DeferredHandoff =
  | { kind: "none" }
  | { kind: "import-only" }
  | { kind: "foreground"; captureLinks: readonly string[] };

export const noHandoff: DeferredHandoff = { kind: "none" };

const captureLinksOf = (argv: readonly string[]) =>
  argv.filter((argument) => argument.startsWith("inkling:"));

const mergedLinks = (current: readonly string[], next: readonly string[]) => [
  ...current,
  ...next.filter((link) => !current.includes(link)),
];

const foreground = (current: DeferredHandoff, links: readonly string[]): DeferredHandoff => ({
  kind: "foreground",
  captureLinks:
    current.kind === "foreground" ? mergedLinks(current.captureLinks, links) : [...new Set(links)],
});

/** Coalesces one second-instance delivery while the background process is already quitting. */
export function deferArgvHandoff(
  current: DeferredHandoff,
  argv: readonly string[],
): DeferredHandoff {
  const invocation = classifyLaunchInvocation(argv);
  if (invocation.opensWindow) return foreground(current, captureLinksOf(argv));
  if (invocation.importInbox && current.kind === "none") return { kind: "import-only" };
  return current;
}

/** macOS delivers capture links outside argv; opening one is user-visible intent. */
export function deferOpenUrlHandoff(current: DeferredHandoff, url: string): DeferredHandoff {
  return foreground(current, url.startsWith("inkling:") ? [url] : []);
}

/** A Dock/activation handoff has no capture payload but still needs a foreground owner. */
export function deferActivateHandoff(current: DeferredHandoff): DeferredHandoff {
  return foreground(current, []);
}

/**
 * Builds arguments for the replacement process. The base is `process.argv.slice(1)`, so
 * unpackaged runs keep their app path and every profile-affecting switch keeps its original form.
 * `--import-inbox` and already-consumed deep links never carry forward from the dying invocation.
 */
const baseRelaunchArgs = (argv: readonly string[]) => {
  const args: string[] = [];
  for (let index = 0; index < argv.length; index += 1) {
    const argument = argv[index];
    if (argument === "--user-data-dir" && index + 1 < argv.length) {
      args.push(argument, argv[++index]);
    } else if (argument !== "--import-inbox" && !argument.startsWith("inkling:")) {
      args.push(argument);
    }
  }
  return args;
};

export function relaunchArgsForHandoff(
  baseArgv: readonly string[],
  handoff: DeferredHandoff,
): string[] | null {
  if (handoff.kind === "none") return null;
  const base = baseRelaunchArgs(baseArgv);
  if (handoff.kind === "import-only") return [...base, "--import-inbox"];
  return [...base, ...handoff.captureLinks];
}

/** Records quitting-phase handoffs and hands them to one replacement process after cleanup. */
export function createQuittingHandoffRelay({
  baseArgv,
  relaunch,
  onError = () => {},
}: {
  baseArgv: readonly string[];
  relaunch: (args: string[]) => void;
  onError?: (error: unknown) => void;
}) {
  let handoff: DeferredHandoff = noHandoff;
  let scheduled = false;
  return {
    recordArgv(argv: readonly string[]) {
      handoff = deferArgvHandoff(handoff, argv);
    },
    recordOpenUrl(url: string) {
      handoff = deferOpenUrlHandoff(handoff, url);
    },
    recordActivate() {
      handoff = deferActivateHandoff(handoff);
    },
    schedule() {
      if (scheduled) return false;
      const args = relaunchArgsForHandoff(baseArgv, handoff);
      if (!args) return false;
      scheduled = true;
      try {
        relaunch(args);
        return true;
      } catch (error) {
        onError(error);
        return false;
      }
    },
  };
}
