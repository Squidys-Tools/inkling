import { describe, expect, it } from "bun:test";
import {
  defaultSignalingUrl,
  hostedAppUrls,
  parseRemoteLink,
  parseSignalData,
  remoteLink,
  signalingUrlOf,
} from "./signal.ts";

const key = "k".repeat(43);

describe("remote links", () => {
  it.each([
    [defaultSignalingUrl, `${hostedAppUrls.latest}#pair=${key}`],
    [
      "wss://signal.example.org",
      `${hostedAppUrls.latest}#pair=${key}&signal=wss%3A%2F%2Fsignal.example.org`,
    ],
  ])("round-trips a link for %s", (signalingUrl, link) => {
    expect(remoteLink(hostedAppUrls.latest, key, signalingUrl)).toBe(link);
    expect(parseRemoteLink(new URL(link).hash)).toEqual({ key, signalingUrl });
  });

  it.each([
    ["no key", "#signal=wss%3A%2F%2Fa.example"],
    ["a short key", "#pair=short"],
    ["a plain-text signaling server", `#pair=${key}&signal=ws%3A%2F%2Fsignal.example.org`],
    ["a signaling server with a query", `#pair=${key}&signal=wss%3A%2F%2Fa.example%2F%3Fx%3D1`],
  ])("refuses a link with %s", (_, hash) => {
    expect(parseRemoteLink(hash)).toBeNull();
  });
});

describe("signalingUrlOf", () => {
  it.each([
    ["wss://signal.example.org/", "wss://signal.example.org"],
    [" wss://signal.example.org/inkling ", "wss://signal.example.org/inkling"],
    ["ws://127.0.0.1:8787", "ws://127.0.0.1:8787"],
    ["ws://localhost:8787", "ws://localhost:8787"],
    ["ws://192.168.1.4:8787", null],
    ["https://signal.example.org", null],
    ["wss://user:pass@signal.example.org", null],
    ["not a url", null],
  ])("reads %j", (value, expected) => {
    expect(signalingUrlOf(value)).toBe(expected);
  });
});

describe("parseSignalData", () => {
  it.each([
    [
      { description: { type: "offer", sdp: "v=0" } },
      { description: { type: "offer", sdp: "v=0" } },
    ],
    [{ description: { type: "rollback", sdp: "" } }, null],
    [
      { candidate: { candidate: "candidate:1", sdpMid: "0", sdpMLineIndex: 0, extra: 1 } },
      { candidate: { candidate: "candidate:1", sdpMid: "0", sdpMLineIndex: 0 } },
    ],
    [{ candidate: { candidate: 1 } }, null],
    ["text", null],
  ])("reads %j", (value, expected) => {
    expect<unknown>(parseSignalData(value)).toEqual(expected);
  });
});
