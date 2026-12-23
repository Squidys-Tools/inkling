// Apart from schema.ts so that `inkling triage` can read them without what an upgrade needs.

export const SCHEMA_VERSION = 14;

// While this setting exists the index is partial: the triggers keep every item they touch
// indexed, and Library.buildSearchIndex adds the rest, so a library opens without waiting for it.
export const searchIndexPendingKey = "search_index_pending";
