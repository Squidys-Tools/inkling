import type { BomComponent, BomEcosystem, BomEcosystemFilter, BomLicenseCount } from "./types.ts";

/** Counts components per ecosystem (`rust`, `javascript`, `asset`). */
export function countByEcosystem(
  components: readonly BomComponent[],
): Record<BomEcosystem, number> {
  const counts: Record<BomEcosystem, number> = { rust: 0, javascript: 0, asset: 0 };
  for (const component of components) {
    counts[component.ecosystem] += 1;
  }
  return counts;
}

/** Counts components per SPDX license expression, sorted most common first then alphabetically. */
export function summarizeLicenses(
  components: readonly BomComponent[],
  ecosystem: BomEcosystemFilter = "all",
): BomLicenseCount[] {
  const counts = new Map<string, number>();
  for (const component of components) {
    if (ecosystem !== "all" && component.ecosystem !== ecosystem) continue;
    counts.set(component.license, (counts.get(component.license) ?? 0) + 1);
  }
  return [...counts.entries()]
    .map(([license, count]) => ({ license, count }))
    .sort((a, b) => b.count - a.count || a.license.localeCompare(b.license, "en"));
}

/** Filters BOM components by ecosystem tab, selected SPDX licenses, and search query. */
export function filterBomComponents(
  components: readonly BomComponent[],
  options: {
    query?: string;
    ecosystem?: BomEcosystemFilter;
    licenses?: ReadonlySet<string>;
  } = {},
): BomComponent[] {
  const ecosystem = options.ecosystem ?? "all";
  const licenses = options.licenses;
  const needle = (options.query ?? "").trim().toLowerCase();

  return components.filter((component) => {
    if (ecosystem !== "all" && component.ecosystem !== ecosystem) return false;
    if (licenses && licenses.size > 0 && !licenses.has(component.license)) return false;
    if (!needle) return true;
    return (
      component.name.toLowerCase().includes(needle) ||
      (component.version?.toLowerCase().includes(needle) ?? false) ||
      component.license.toLowerCase().includes(needle) ||
      component.ecosystem.includes(needle) ||
      (component.description?.toLowerCase().includes(needle) ?? false)
    );
  });
}
