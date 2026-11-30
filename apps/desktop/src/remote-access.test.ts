import { describe, expect, it, mock } from "bun:test";

mock.module("electron", () => ({ BrowserWindow: undefined }));
const { peerStatusOf, readPreferences, webAccessParts } = await import("./remote-access.ts");

describe("remote access", () => {
  it.each([
    ["inkling-peer:online", { status: "online", message: null }],
    [
      "inkling-peer:error:Signaling refused: 401",
      { status: "error", message: "Signaling refused: 401" },
    ],
    ["inkling-peer:hacked", null],
    ["inkling", null],
  ])("reads the peer page title %j", (title, expected) => {
    expect<unknown>(peerStatusOf(title)).toEqual(expected);
  });

  it.each([
    [null, { enabled: false, signalingUrl: null }],
    ["not json", { enabled: false, signalingUrl: null }],
    [
      '{"enabled":true,"signalingUrl":"wss://signal.example.org/"}',
      { enabled: true, signalingUrl: "wss://signal.example.org" },
    ],
    [
      '{"enabled":"yes","signalingUrl":"http://signal.example.org"}',
      { enabled: false, signalingUrl: null },
    ],
  ])("reads saved preferences %j", (text, expected) => {
    expect(readPreferences(text)).toEqual(expected);
  });

  it("takes the origin and key from the web access link", () => {
    expect(webAccessParts(`http://127.0.0.1:4321/#pair=${"k".repeat(43)}`)).toEqual({
      origin: "http://127.0.0.1:4321",
      key: "k".repeat(43),
    });
    expect(webAccessParts(null)).toBeNull();
    expect(webAccessParts("http://127.0.0.1:4321/")).toBeNull();
  });
});
