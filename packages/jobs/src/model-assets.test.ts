import { expect, test } from "bun:test";
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  downloadModelAsset,
  ensureModelAsset,
  publishVerifiedAsset,
  sharedModelAssetPath,
  type ModelAsset,
} from "./model-assets.ts";

const bytes = Buffer.from("shared model bytes");
const asset: ModelAsset = {
  path: "model.bin",
  url: `data:application/octet-stream;base64,${bytes.toString("base64")}`,
  sha256: createHash("sha256").update(bytes).digest("hex"),
};

function scratch() {
  const root = mkdtempSync(join(tmpdir(), "inkling-model-assets-"));
  return {
    root,
    local: join(root, "library", "models", "text", "model.bin"),
    shared: join(root, "shared", "text", "model.bin"),
    close: () => rmSync(root, { recursive: true, force: true }),
  };
}

test("shared model paths change with the pinned asset hash", () => {
  const first = sharedModelAssetPath("cache", "text", asset);
  const updated = sharedModelAssetPath("cache", "text", { ...asset, sha256: "0".repeat(64) });
  expect(first).not.toBe(updated);
  expect(first).toContain(asset.sha256);
});

test("a hash-matching shared model is used without downloading or copying it", async () => {
  const { root, local, shared, close } = scratch();
  try {
    mkdirSync(join(root, "shared", "text"), { recursive: true });
    writeFileSync(shared, bytes);
    const originalFetch = globalThis.fetch;
    globalThis.fetch = (async () => {
      throw new Error("unexpected model download");
    }) as unknown as typeof fetch;
    try {
      await expect(
        ensureModelAsset({ path: local, asset, allowDownload: false, sharedPath: shared }),
      ).resolves.toBe(shared);
    } finally {
      globalThis.fetch = originalFetch;
    }
    expect(existsSync(local)).toBe(false);
  } finally {
    close();
  }
});

test("a valid library model seeds the shared cache without copying it out of the library", async () => {
  const { root, local, shared, close } = scratch();
  try {
    mkdirSync(join(root, "library", "models", "text"), { recursive: true });
    writeFileSync(local, bytes);
    await expect(
      ensureModelAsset({ path: local, asset, allowDownload: false, sharedPath: shared }),
    ).resolves.toBe(local);
    expect(Buffer.from(await readFile(shared)).equals(bytes)).toBe(true);
    expect(existsSync(local)).toBe(true);
  } finally {
    close();
  }
});

test("a missing shared model downloads once into the shared cache, not the library", async () => {
  const { local, shared, close } = scratch();
  try {
    await expect(
      ensureModelAsset({ path: local, asset, allowDownload: true, sharedPath: shared }),
    ).resolves.toBe(shared);
    expect(Buffer.from(await readFile(shared)).equals(bytes)).toBe(true);
    expect(existsSync(local)).toBe(false);
  } finally {
    close();
  }
});

test("concurrent first downloads both use the one verified shared file", async () => {
  const { local, shared, close } = scratch();
  try {
    const paths = await Promise.all([
      ensureModelAsset({ path: local, asset, allowDownload: true, sharedPath: shared }),
      ensureModelAsset({ path: local, asset, allowDownload: true, sharedPath: shared }),
    ]);
    expect(paths).toEqual([shared, shared]);
    expect(Buffer.from(await readFile(shared)).equals(bytes)).toBe(true);
    expect(existsSync(local)).toBe(false);
  } finally {
    close();
  }
});

test("a corrupt cached model is replaced only by bytes that verify", async () => {
  const { root, shared, close } = scratch();
  try {
    mkdirSync(join(root, "shared", "text"), { recursive: true });
    writeFileSync(shared, "corrupt");
    await expect(downloadModelAsset(shared, asset)).resolves.toBe(shared);
    expect(Buffer.from(await readFile(shared)).equals(bytes)).toBe(true);
    expect(readdirSync(join(root, "shared", "text")).some((name) => name.endsWith(".part"))).toBe(
      false,
    );
  } finally {
    close();
  }
});

test("publishing a seed keeps a winner's verified file in place", async () => {
  const { root, local, shared, close } = scratch();
  try {
    mkdirSync(join(root, "library", "models", "text"), { recursive: true });
    mkdirSync(join(root, "shared", "text"), { recursive: true });
    writeFileSync(local, bytes);
    writeFileSync(shared, bytes);
    const winner = statSync(shared);

    await expect(publishVerifiedAsset(local, shared, asset.sha256)).resolves.toBe(shared);

    const published = statSync(shared);
    expect(published.dev).toBe(winner.dev);
    expect(published.ino).toBe(winner.ino);
    expect(Buffer.from(await readFile(shared)).equals(bytes)).toBe(true);
    expect(readdirSync(join(root, "shared", "text")).some((name) => name.endsWith(".part"))).toBe(
      false,
    );
  } finally {
    close();
  }
});

test("a download with the wrong hash leaves the existing model unchanged", async () => {
  const { root, shared, close } = scratch();
  try {
    mkdirSync(join(root, "shared", "text"), { recursive: true });
    writeFileSync(shared, "existing model");
    const wrongHashAsset = { ...asset, sha256: "0".repeat(64) };

    await expect(downloadModelAsset(shared, wrongHashAsset)).rejects.toThrow(
      "model asset failed its SHA-256 check",
    );

    expect(await readFile(shared, "utf8")).toBe("existing model");
    expect(readdirSync(join(root, "shared", "text")).some((name) => name.endsWith(".part"))).toBe(
      false,
    );
  } finally {
    close();
  }
});
