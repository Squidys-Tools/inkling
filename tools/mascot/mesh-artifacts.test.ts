import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { artifacts } from "./mesh-artifacts.ts";

const root = resolve(import.meta.dir, "../..");

describe("the committed mascot artifacts", () => {
  for (const [path, expected] of artifacts()) {
    test(`${path} matches a fresh pass over the mesh geometry`, () => {
      // A Windows checkout may hand back CRLF; the generator always writes LF.
      const committed = readFileSync(resolve(root, path), "utf8").replaceAll("\r\n", "\n");
      expect(
        committed === expected,
        `${path} drifted from the generator: run \`bun tools/mascot/mesh-artifacts.ts\``,
      ).toBe(true);
    });
  }
});

describe("the README/installer loop", () => {
  const loop = () => artifacts().find(([path]) => path.endsWith("inkling-splash-loop.svg"))![1];

  // Regression: Safari ignores path() in CSS `d`, so the outline froze on iPhone.
  test("moves outlines with SMIL d tracks, not CSS d: path() keyframes", () => {
    const svg = loop();
    expect(svg).not.toContain("d:path(");
    expect(svg).toContain('<animate attributeName="d"');
  });

  test("gives every SMIL track one value per key time, from 0 to 1 and strictly increasing", () => {
    const tracks = [...loop().matchAll(/keyTimes="([^"]+)" values="([^"]+)"/g)];
    expect(tracks.length).toBeGreaterThan(0);
    for (const [, keyTimes = "", values = ""] of tracks) {
      const keys = keyTimes.split(";").map(Number);
      expect(values.split(";")).toHaveLength(keys.length);
      expect(keys[0]).toBe(0);
      expect(keys.at(-1)).toBe(1);
      for (let i = 1; i < keys.length; i++) expect(keys[i]!).toBeGreaterThan(keys[i - 1]!);
    }
  });
});

describe("the still", () => {
  const still = () => artifacts().find(([path]) => path.endsWith("inkling-splash-still.svg"))![1];

  test("has nothing animated, for readers who ask for reduced motion", () => {
    expect(still()).not.toContain("<animate");
    expect(still()).not.toContain("<style");
  });
});

describe("the artifact set", () => {
  test("covers every file a consumer reads", () => {
    const paths = artifacts().map(([path]) => path);
    for (const path of [
      "docs/assets/mascots/inkling-splash-idle.svg",
      "docs/assets/mascots/inkling-splash-wink.svg",
      "docs/assets/mascots/inkling-splash-wide.svg",
      "docs/assets/mascots/inkling-splash-notify.svg",
      "docs/assets/mascots/inkling-splash-loop.svg",
      "docs/assets/mascots/inkling-splash-still.svg",
      "apps/site/src/landing/blot-paths.json",
    ])
      expect(paths).toContain(path);
  });
});
