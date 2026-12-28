// Effect-free, so the renderer and the site's demo can import it without pulling in Effect.

/** The most cards one keystroke's text search answers: a screenful, never the whole page. */
export const instantSearchLimit = 48;

const HAS_SEARCHABLE_CHAR = /[\p{L}\p{N}]/u;
const SEARCH_TOKEN_RE = /[\p{L}\p{N}]+(?:['_-][\p{L}\p{N}]+)*/gu;

/**
 * Normalizes a user search string by collapsing whitespace and returning `""`
 * for empty, whitespace-only, or punctuation-only queries.
 */
export function normalizeSearchQuery(query: string): string {
  const collapsed = query.replace(/\s+/gu, " ").trim();
  if (!collapsed || !HAS_SEARCHABLE_CHAR.test(collapsed)) {
    return "";
  }
  return collapsed;
}

/**
 * Splits a search query into normalized lowercase searchable tokens, returning
 * an empty array for empty or punctuation-only inputs.
 */
export function tokenizeSearchQuery(query: string): string[] {
  const normalized = normalizeSearchQuery(query);
  if (!normalized) {
    return [];
  }
  const matches = normalized.toLocaleLowerCase().match(SEARCH_TOKEN_RE);
  return matches ?? [];
}

/** Returns true when a query contains at least one searchable letter or digit. */
export function hasSearchableQuery(query: string): boolean {
  return normalizeSearchQuery(query).length > 0;
}
