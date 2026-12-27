import type { ShellThumbnailReply, ShellThumbnailRequest } from "@inkling/contracts/jobs";
import { ipcPort } from "@inkling/rpc-electron/ipc-port";
import { randomUUID } from "node:crypto";
import type { ShellThumbnail } from "./video-poster.ts";
import { runWorker } from "./worker-process.ts";

// The worker process, forked by the process that owns the library, on the other end of its IPC
// channel.

// The system thumbnailer is Electron's, so only the desktop app can lend it: the parent says
// whether to ask. Without it, posters come from the local decoder alone.
const pending = new Map<string, (png: Uint8Array | null) => void>();
const shell: ShellThumbnail | undefined = process.argv.includes("--shell-thumbnails")
  ? (path, edge) =>
      new Promise((resolve) => {
        const id = randomUUID();
        pending.set(id, resolve);
        const request: ShellThumbnailRequest = { type: "shell-thumbnail", id, path, edge };
        process.send?.(request);
      })
  : undefined;

const stop = runWorker(ipcPort(process), shell);
process.on("message", (message) => {
  const type = (message as { type?: unknown } | null)?.type;
  if (type === "shell-thumbnail") {
    const reply = message as ShellThumbnailReply;
    pending.get(reply.id)?.(reply.png);
    pending.delete(reply.id);
  }
  if (type === "shutdown") stop();
});
// The library went away without asking: nothing is left to answer.
process.on("disconnect", stop);
