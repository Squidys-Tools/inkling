import { log } from "@inkling/rpc-electron/log";
import { createHash, randomUUID } from "node:crypto";
import { createReadStream, createWriteStream } from "node:fs";
import { link, mkdir, rename, rm } from "node:fs/promises";
import { dirname, join } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import type { ReadableStream as WebReadableStream } from "node:stream/web";

async function sha256File(path: string) {
  const hash = createHash("sha256");
  for await (const chunk of createReadStream(path)) hash.update(chunk);
  return hash.digest("hex");
}

export type ModelAsset = { path: string; url: string; sha256: string };

export const hasSha256 = (path: string, expected: string) =>
  sha256File(path).then(
    (hash) => hash === expected,
    () => false,
  );

// A shared entry is content-addressed: two worktrees on different model pins
// never replace each other's bytes.
export const sharedModelAssetPath = (root: string, name: string, asset: ModelAsset) =>
  join(root, name, asset.sha256, asset.path);

async function moveVerifiedAsset(partialPath: string, path: string, expectedHash: string) {
  if (await hasSha256(path, expectedHash)) {
    // Another worktree finished the same immutable asset first.
    await rm(partialPath, { force: true });
    return path;
  }
  try {
    await rename(partialPath, path);
    return path;
  } catch {
    if (await hasSha256(path, expectedHash)) {
      await rm(partialPath, { force: true });
      return path;
    }
    // Windows cannot rename over the corrupt or partial file this cache is replacing.
    await rm(path, { force: true });
    try {
      await rename(partialPath, path);
      return path;
    } catch (replacementError) {
      if (await hasSha256(path, expectedHash)) {
        await rm(partialPath, { force: true });
        return path;
      }
      throw replacementError;
    }
  }
}

export async function publishVerifiedAsset(sourcePath: string, path: string, expectedHash: string) {
  const partialPath = `${path}.${process.pid}.${randomUUID()}.part`;
  try {
    await link(sourcePath, partialPath);
    return await moveVerifiedAsset(partialPath, path, expectedHash);
  } catch (error) {
    await rm(partialPath, { force: true }).catch(() => {});
    throw error;
  }
}

// Seeding is best-effort: a cache hard link must never make the worker's real
// asset unavailable, and a simultaneous writer simply wins.
async function seedSharedAsset(sourcePath: string, sharedPath: string, expectedHash: string) {
  try {
    if (await hasSha256(sharedPath, expectedHash)) return;
    await mkdir(dirname(sharedPath), { recursive: true });
    await publishVerifiedAsset(sourcePath, sharedPath, expectedHash);
  } catch {
    // The next cold worktree can still download into the cache.
  }
}

// Returns an asset whose bytes match its manifest hash, preferring the library,
// then a bundle, then the shared cache.
export async function ensureModelAsset({
  path,
  asset,
  allowDownload,
  bundledPath,
  sharedPath,
}: {
  path: string;
  asset: ModelAsset;
  allowDownload: boolean;
  bundledPath?: string;
  sharedPath?: string;
}) {
  if (await hasSha256(path, asset.sha256)) {
    if (sharedPath) await seedSharedAsset(path, sharedPath, asset.sha256);
    return path;
  }
  if (bundledPath && (await hasSha256(bundledPath, asset.sha256))) {
    if (sharedPath) await seedSharedAsset(bundledPath, sharedPath, asset.sha256);
    return bundledPath;
  }
  if (sharedPath && (await hasSha256(sharedPath, asset.sha256))) return sharedPath;
  if (!allowDownload) throw new Error("model assets are unavailable for search");
  return downloadModelAsset(sharedPath ?? path, asset);
}

// The bytes land beside the target and move into place only once they verify,
// so an interrupted download never leaves a file that passes for cached. A
// shared cache can have concurrent first downloads; the winner's identical
// bytes are used rather than treating the loser as a failure.
export async function downloadModelAsset(path: string, { url, sha256: expectedHash }: ModelAsset) {
  await mkdir(dirname(path), { recursive: true });
  const partialPath = `${path}.${process.pid}.${randomUUID()}.part`;
  const started = performance.now();
  try {
    const response = await fetch(url);
    if (!response.ok || !response.body) {
      throw new Error(`model download failed with HTTP ${response.status}`);
    }
    await pipeline(
      Readable.fromWeb(response.body as unknown as WebReadableStream<Uint8Array>),
      createWriteStream(partialPath, { flags: "wx" }),
    );
    if ((await sha256File(partialPath)) !== expectedHash) {
      throw new Error("model asset failed its SHA-256 check");
    }
    const installed = await moveVerifiedAsset(partialPath, path, expectedHash);
    log("info", "model downloaded", { took: Math.round(performance.now() - started) });
    return installed;
  } catch (error) {
    log("warn", "a model could not be downloaded", {}, error);
    await rm(partialPath, { force: true });
    throw error;
  }
}
