import { describe, expect, it } from "bun:test";
import { roomIdPattern } from "inkling-library-core/signal";
import { checkProof, fingerprintOf, proveKey, roomFor } from "./keys.ts";

const browserFp = "sha-256 AA:BB";
const libraryFp = "sha-256 CC:DD";

describe("proofs", () => {
  it("accepts the other end's proof only for the same key, role and fingerprints", async () => {
    const proof = await proveKey("key", "browser", browserFp, libraryFp);
    expect(await checkProof("key", "browser", proof, browserFp, libraryFp)).toBe(true);
    expect(await checkProof("other", "browser", proof, browserFp, libraryFp)).toBe(false);
    expect(await checkProof("key", "library", proof, browserFp, libraryFp)).toBe(false);
    // A server in the middle shows each end a different fingerprint for the other.
    expect(await checkProof("key", "browser", proof, browserFp, "sha-256 EE:FF")).toBe(false);
    expect(await checkProof("key", "browser", "!!not base64", browserFp, libraryFp)).toBe(false);
  });
});

describe("fingerprintOf", () => {
  it.each([
    ["v=0\r\na=fingerprint:SHA-256 ab:cd:ef\r\na=setup:actpass\r\n", "sha-256 AB:CD:EF"],
    [
      "v=0\r\na=fingerprint:sha-256 AB:CD\r\nm=application\r\na=fingerprint:sha-256 AB:CD\r\n",
      "sha-256 AB:CD",
    ],
    // A media-level fingerprint overrides the session's, so two that differ are refused.
    [
      "v=0\r\na=fingerprint:sha-256 AB:CD\r\nm=application\r\na=fingerprint:sha-256 EE:FF\r\n",
      null,
    ],
    ["v=0\r\na=setup:actpass\r\n", null],
    [undefined, null],
  ])("reads %j", (sdp, expected) => {
    expect(fingerprintOf(sdp)).toBe(expected);
  });
});

describe("roomFor", () => {
  it("is a stable room id that does not contain the key", async () => {
    const room = await roomFor("secret-key");
    expect(room).toMatch(roomIdPattern);
    expect(room).toBe(await roomFor("secret-key"));
    expect(room).not.toBe(await roomFor("secret-kez"));
  });
});
