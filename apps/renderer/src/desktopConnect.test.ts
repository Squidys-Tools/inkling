import { afterEach, describe, expect, test } from "bun:test";
import { UpdateChannel as PbUpdateChannel, UpdateStatus as PbUpdateStatus } from "inkling-rpc";
import {
  clearConnectDesktopSubBridgeCache,
  createConnectDesktopSubBridges,
  mapUpdateSnapshot,
} from "./desktopConnect.ts";

afterEach(() => {
  clearConnectDesktopSubBridgeCache();
});

describe("desktopConnect", () => {
  test("caches desktop sub-bridge instances per normalized baseUrl and token", () => {
    const a = createConnectDesktopSubBridges("http://127.0.0.1:41930/", "tok-1");
    const b = createConnectDesktopSubBridges("http://127.0.0.1:41930", " tok-1 ");
    const c = createConnectDesktopSubBridges("http://127.0.0.1:41930", "tok-2");
    const d = createConnectDesktopSubBridges("http://127.0.0.1:41931", "tok-1");

    expect(a).toBe(b);
    expect(a).not.toBe(c);
    expect(a).not.toBe(d);
  });

  test("maps protobuf update snapshots accurately across states", () => {
    expect(mapUpdateSnapshot(undefined)).toMatchObject({
      status: "idle",
      channel: "latest",
      progress: null,
    });
    expect(
      mapUpdateSnapshot({
        status: PbUpdateStatus.DOWNLOADING,
        channel: PbUpdateChannel.NIGHTLY,
        automaticUpdates: false,
        currentVersion: "0.1.1",
        downloadedBytes: 50n,
        totalBytes: 200n,
        release: { version: "0.2.0-nightly.1" },
      } as Parameters<typeof mapUpdateSnapshot>[0]),
    ).toMatchObject({
      status: "downloading",
      channel: "nightly",
      automaticUpdates: false,
      availableVersion: "0.2.0-nightly.1",
      downloadedVersion: null,
      progress: 25,
    });
  });

  test("keeps a failed download or install retryable", () => {
    const failed = (status: PbUpdateStatus) =>
      mapUpdateSnapshot({
        status,
        errorMessage: "no space left",
        release: { version: "0.3.0" },
      } as Parameters<typeof mapUpdateSnapshot>[0]);
    expect(failed(PbUpdateStatus.ERROR)).toMatchObject({
      status: "error",
      errorContext: "download",
      availableVersion: "0.3.0",
      downloadedVersion: null,
    });
    expect(failed(PbUpdateStatus.READY)).toMatchObject({
      status: "error",
      errorContext: "install",
      downloadedVersion: "0.3.0",
    });
  });
});
