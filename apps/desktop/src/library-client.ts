import { LibraryRpcs } from "@inkling/contracts";
import { layerPlatform } from "@inkling/rpc-electron/client-main";
import { connect } from "@inkling/rpc-electron/promise-client";
import type { Port } from "@inkling/rpc-electron/server";

const open = (port: Port) => connect(LibraryRpcs, layerPlatform(port));
export type LibraryClient = Awaited<ReturnType<typeof open>>["client"];

/**
 * Main's own client to the library, so capture links save with no window open. Each
 * restart of the library service brings a new port; calls made before the first one
 * wait for it.
 */
export function mainLibraryClient() {
  const firstPort = Promise.withResolvers<void>();
  let connection: ReturnType<typeof open> | undefined;
  return {
    onPort(port: Port) {
      const previous = connection;
      connection = open(port);
      firstPort.resolve();
      void previous?.then(({ close }) => close()).catch(() => {});
    },
    async client() {
      await firstPort.promise;
      return (await connection!).client;
    },
  };
}
