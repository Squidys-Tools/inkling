import type { Command } from "inkling-library-core/shortcuts";

/** Open modal dialogs. Toasts are `role="dialog"` too, but with `aria-modal="false"`. */
export const modal =
  '[role="dialog"]:not([aria-modal="false"]), [role="alertdialog"]:not([aria-modal="false"])';

const handlers = new Map<Command, () => void>();

/**
 * Commands a mounted component answers itself (focus search, open the file
 * picker, slide the sidebar). The last component to register a command owns it.
 */
export function handleCommand(command: Command, handler: () => void) {
  handlers.set(command, handler);
  return () => {
    if (handlers.get(command) === handler) handlers.delete(command);
  };
}

export const handledCommands = (): ReadonlySet<Command> => new Set(handlers.keys());

/** Runs the command's handler, and says whether one was registered. */
export function runHandledCommand(command: Command) {
  const handler = handlers.get(command);
  handler?.();
  return Boolean(handler);
}
