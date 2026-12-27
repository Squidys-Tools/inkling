import { afterAll, beforeAll, describe, expect, it, mock } from "bun:test";
import type { ToBrowser } from "inkling-library-core/signal";

type FakePeer = { connection: EventTarget & { connectionState: string } };
const peers: FakePeer[] = [];
void mock.module("./peer.ts", () => ({
  KeyRefused: class KeyRefused extends Error {},
  startPeer: () => {
    const connection = Object.assign(new EventTarget(), { connectionState: "new" });
    const peer = {
      connection,
      trusted: new Promise(() => {}),
      offer: async () => {},
      receive: async () => {},
      close: () => {},
    };
    peers.push(peer);
    return peer;
  },
}));

const socketOpened = Promise.withResolvers<FakeSocket>();
class FakeSocket extends EventTarget {
  static OPEN = 1;
  readyState = 1;
  constructor() {
    super();
    socketOpened.resolve(this);
  }
  send() {}
  close() {}
  deliver(message: ToBrowser) {
    this.dispatchEvent(Object.assign(new Event("message"), { data: JSON.stringify(message) }));
  }
}

const timers = new Map<number, () => void>();
let lastTimer = 0;
function runNextTimer() {
  const [[id, run]] = timers;
  timers.delete(id);
  run();
}
const realWebSocket = globalThis.WebSocket;
const realSetTimeout = globalThis.setTimeout;
const realClearTimeout = globalThis.clearTimeout;
beforeAll(() => {
  globalThis.WebSocket = FakeSocket as never;
  globalThis.setTimeout = ((run: () => void) => (timers.set(++lastTimer, run), lastTimer)) as never;
  globalThis.clearTimeout = ((id: number) => void timers.delete(id)) as never;
});
afterAll(() => {
  globalThis.WebSocket = realWebSocket;
  globalThis.setTimeout = realSetTimeout;
  globalThis.clearTimeout = realClearTimeout;
});

function fail(peer: FakePeer) {
  peer.connection.connectionState = "failed";
  peer.connection.dispatchEvent(new Event("connectionstatechange"));
}

describe("connectRemote", () => {
  it("says the network blocks the computer once attempts it reached keep failing", async () => {
    const { connectRemote } = await import("./browserPeer.ts");
    const statuses: string[] = [];
    connectRemote({
      key: "key",
      signalingUrl: "wss://signal.example.org",
      sessionToken: async () => "token",
      onSocket: () => {},
      onStatus: (status) => statuses.push(status),
    });
    const signaling = await socketOpened.promise;
    signaling.deliver({ type: "library", online: true });
    expect(statuses.at(-1)).toBe("connecting");

    fail(peers.at(-1)!);
    expect(statuses.at(-1)).toBe("connecting");
    runNextTimer();
    fail(peers.at(-1)!);
    expect(statuses.at(-1)).toBe("unreachable");
    runNextTimer();
    expect(statuses.at(-1)).toBe("unreachable");

    // The computer leaving and coming back is a fresh start, not the same blocked network.
    signaling.deliver({ type: "library", online: false });
    expect(statuses.at(-1)).toBe("offline");
    signaling.deliver({ type: "library", online: true });
    expect(statuses.at(-1)).toBe("connecting");
  });
});
