import {
  countByEcosystem,
  filterBomComponents,
  summarizeLicenses,
  type BomComponent,
  type BomDocument,
  type BomEcosystem,
  type BomEcosystemFilter,
} from "inkling-bom";

export type { BomComponent, BomDocument, BomEcosystem, BomEcosystemFilter };

/** Backwards-compatible alias for one component row rendered in Open source licenses. */
export type ThirdPartyLicense = BomComponent;

/** Each license with how many notices carry it, most common first, ties sorted alphabetically. */
export function licenseCounts(
  entries: readonly BomComponent[],
  ecosystem: BomEcosystemFilter = "all",
): Array<[license: string, count: number]> {
  return summarizeLicenses(entries, ecosystem).map(({ license, count }) => [license, count]);
}

/** Counts components grouped by ecosystem (`rust`, `javascript`, `asset`). */
export function ecosystemCounts(entries: readonly BomComponent[]): Record<BomEcosystem, number> {
  return countByEcosystem(entries);
}

/** Filters BOM components by query, selected SPDX licenses, and optional ecosystem tab. */
export function filterLicenses(
  entries: readonly BomComponent[],
  query: string,
  licenses: ReadonlySet<string>,
  ecosystem: BomEcosystemFilter = "all",
): BomComponent[] {
  return filterBomComponents(entries, { query, licenses, ecosystem });
}
