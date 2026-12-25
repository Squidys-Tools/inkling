import type { LibraryCard } from "@inkling/contracts";
import { COLOR_MATCH_COVERAGE, type ColorFamily, rankByColor } from "@inkling/ingestion/colors";
import { Effect } from "effect";
import type { StorageContext } from "./context.ts";
import { cardFromRow, type ItemRow, qualifiedItemColumns } from "./rows.ts";
import { clampLimit } from "./shared.ts";

export function makeColorSearch({ sql }: StorageContext) {
  /** Reranks search results by the colors a query names. A query of only colors also
   *  brings in the images that show them most, after any card whose words name them. */
  const searchByColor = Effect.fnUntraced(function* (
    cards: ReadonlyArray<LibraryCard>,
    families: ReadonlyArray<ColorFamily>,
    {
      limit = 100,
      onlyColors = false,
      only = null,
    }: {
      limit?: number;
      onlyColors?: boolean;
      /** When given, the only items that may be brought in. */
      only?: ReadonlyArray<string> | null;
    } = {},
  ) {
    const cap = clampLimit(limit, 100, 200);
    const wanted = JSON.stringify(families);
    const shown = onlyColors
      ? yield* sql<ItemRow>`SELECT ${sql.literal(qualifiedItemColumns)} FROM items i
          JOIN (SELECT item_id, COUNT(*) AS matched, SUM(coverage) AS coverage FROM item_colors
            WHERE family IN (SELECT value FROM json_each(${wanted}))
            AND coverage >= ${COLOR_MATCH_COVERAGE} GROUP BY item_id) c ON c.item_id = i.id
          WHERE i.archived = 0
          AND ${only ? sql`i.id IN (SELECT value FROM json_each(${JSON.stringify(only)}))` : sql.literal("1")}
          ORDER BY c.matched DESC, c.coverage DESC, i.updated_at DESC LIMIT ${cap}`
      : [];
    const candidates = [
      ...new Map([...cards, ...shown.map(cardFromRow)].map((card) => [card.id, card])).values(),
    ];
    const rows = yield* sql<{ item_id: string; family: ColorFamily }>`SELECT item_id, family
      FROM item_colors WHERE coverage >= ${COLOR_MATCH_COVERAGE}
      AND family IN (SELECT value FROM json_each(${wanted}))
      AND item_id IN (SELECT value FROM json_each(${JSON.stringify(candidates.map((card) => card.id))}))`;
    const measured = new Map<string, Set<ColorFamily>>();
    for (const row of rows)
      measured.set(row.item_id, (measured.get(row.item_id) ?? new Set()).add(row.family));
    return rankByColor(candidates, families, measured).slice(0, cap);
  });
  return { searchByColor };
}
