export type BomEcosystem = "rust" | "javascript" | "asset";

export type BomEcosystemFilter = "all" | BomEcosystem;

export interface BomComponent {
  id: string;
  name: string;
  version: string | null;
  ecosystem: BomEcosystem;
  license: string;
  sourceUrl: string | null;
  description?: string;
  noticeText: string;
}

export interface BomLicenseCount {
  license: string;
  count: number;
}

export interface BomDocument {
  schemaVersion: 1;
  appVersion: string;
  ecosystems: Record<BomEcosystem, number>;
  licenseSummary: BomLicenseCount[];
  components: BomComponent[];
}

export interface CollectBomOptions {
  /** Additional node_modules package directories resolved by the Vite bundler. */
  bundledPackageDirs?: Iterable<string>;
  /** Include inline font, icon, and UI asset credits (default true). */
  includeAssets?: boolean;
  /** Optional Cargo registry cache root used to read exact SPDX crate metadata offline. */
  cargoHome?: string;
}
