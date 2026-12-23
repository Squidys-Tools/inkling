// Call the live verification library through its paired loopback web RPC.
// Used only for named library APIs a window control cannot reach, such as link import.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { Schema } from "effect";
import WebSocket from "ws";
import { ImportLinksInput, WebLibraryRpcs } from "@inkling/contracts";
import { connectWith } from "@inkling/rpc-electron/promise-client";
import { layerWebSocket } from "@inkling/rpc-electron/client-websocket";
import { runStates } from "./clean-dev.ts";

const WebAccessFile = Schema.Struct({
  enabled: Schema.Boolean,
  port: Schema.Number,
  token: Schema.String,
});
const decodeWebAccessFile = Schema.decodeUnknownSync(WebAccessFile);
const decodeImportLinksInput = Schema.decodeUnknownSync(ImportLinksInput);

function fail(message: string): never {
  console.error(`verify-inkling library-rpc: ${message}`);
  process.exit(1);
}

const currentRun = () => {
  const runs = runStates().sort((a, b) => b.startedAt.localeCompare(a.startedAt));
  if (runs.length === 0) fail("no run found under .dev; start one with `launch`");
  return runs[0];
};

const openSocket = async (url: string, headers: Record<string, string>) => {
  const socket = new WebSocket(url, { headers });
  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => {
      socket.terminate();
      reject(new Error("web RPC WebSocket timed out"));
    }, 5000);
    socket.once("open", () => {
      clearTimeout(timer);
      resolve();
    });
    socket.once("error", (error) => {
      clearTimeout(timer);
      reject(error);
    });
  });
  return socket;
};

/** Pairs without printing the token, then opens the web-safe library RPC group. */
async function connectLibrary() {
  const run = currentRun();
  const settingsPath = join(run.library, "web-access.json");
  let settings: typeof WebAccessFile.Type;
  try {
    settings = decodeWebAccessFile(JSON.parse(readFileSync(settingsPath, "utf8")));
  } catch {
    fail("web-access.json is missing or unreadable; turn Web access on first");
  }
  if (!settings.enabled) fail("web access is off; turn it on in Settings first");
  const origin = `http://127.0.0.1:${settings.port}`;
  const paired = await fetch(`${origin}/api/pair`, {
    method: "POST",
    headers: { "Content-Type": "application/json", Origin: origin },
    body: JSON.stringify({ token: settings.token }),
  });
  if (paired.status !== 204) fail(`pairing answered HTTP ${paired.status}`);
  const cookie = paired.headers.get("set-cookie")?.split(";")[0];
  if (!cookie) fail("pairing set no cookie");
  const socket = await openSocket(`${origin.replace("http", "ws")}/rpc`, {
    Cookie: cookie,
    Origin: origin,
  });
  try {
    const connection = await connectWith(WebLibraryRpcs, layerWebSocket(socket));
    return { connection, socket };
  } catch (error) {
    socket.close();
    throw error;
  }
}

const print = (value: unknown) => console.log(JSON.stringify(value, null, 2));

const [action, ...rest] = process.argv.slice(2);
const linked = await connectLibrary();
try {
  if (action === "import-links" && rest.length === 1) {
    const input = decodeImportLinksInput(JSON.parse(readFileSync(rest[0], "utf8")));
    print(await linked.connection.client.importLinks(input));
  } else if (action === "last-link-import" && rest.length === 0) {
    print(await linked.connection.client.lastLinkImport({}));
  } else if (action === "undo-link-import" && rest.length === 1) {
    print(await linked.connection.client.undoLinkImport({ batch: rest[0] }));
  } else {
    fail(
      "usage: library-rpc.ts import-links <input.json> | last-link-import | undo-link-import <batch>",
    );
  }
} finally {
  linked.socket.close();
  await linked.connection.close();
}
