import type { ImageFingerprint } from "@inkling/ingestion/image-fingerprint";
import type { SqlClient } from "effect/sql/SqlClient";
import type { JobQueue } from "./jobs.ts";

/** A finished WebP card image and the oriented size of its source. */
export type Thumbnail = { bytes: Uint8Array; width?: number | null; height?: number | null };

export type StorageMedia = {
  inspectImage?: (
    bytes: Buffer,
  ) => Promise<{ width: number | undefined; height: number | undefined } | null | undefined>;
  /** What near-identical images share, or null when the image cannot be read cheaply. */
  fingerprintImage?: (bytes: Buffer) => Promise<ImageFingerprint | null>;
  createSnapshot?: (source: string, destination: string) => Promise<void>;
};

export type StorageContext = {
  sql: SqlClient;
  jobs: JobQueue["Service"];
  databasePath: string;
  appVersion: string;
  assetsRoot: string;
  assetsDirectory: string;
  fts5Enabled: boolean;
  media: StorageMedia;
};
