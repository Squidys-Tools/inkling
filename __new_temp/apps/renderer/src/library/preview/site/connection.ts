import type { LibraryClient } from "../../connection.ts";

// Stands in for library/connection.ts in the site's /demo/ build (siteDemo in
// apps/renderer/vite.config.ts). The demo only ever reaches the in-memory library,
// so it ships no RPC transport and none of Effect. Keep the exports in step.
export type { LibraryClient };

let preview: Promise<LibraryClient> | undefined;

export function libraryClient(): Promise<LibraryClient> {
  preview ??= import("../client.ts").then(({ createPreviewClient }) => createPreviewClient());
  return preview;
}

/** The in-memory library never restarts. */
export function onReconnect(_listener: (client: LibraryClient) => void) {
  return () => {};
}
