import type {
  CardScope,
  ItemRecord,
  Job,
  LibraryCard,
  LibraryChange,
  Space,
} from "inkling-library-core";
import { instantSearchLimit } from "inkling-library-core/search";
import { colorQuery, rankByColor } from "inkling-library-core/web/colors";
import { ITEM_KINDS, type ItemKind } from "inkling-library-core/web/item-kind";
import { markdownToPlainText } from "inkling-library-core/web/markdown-text";
import { mentionsSubject, smartSpaceSubjects } from "inkling-library-core/web/photo-subjects";
import { nearestTerms } from "inkling-library-core/web/typos";
import { WasmDemoSearchIndex, initSearchWasm } from "inkling-wasm/search";
import { normalizeHttpUrl, urlKey } from "inkling-library-core/web/url";
import { displayKind, toCardView } from "../cardModel.ts";
import type { LibraryClient } from "../connection.ts";
import {
  seedArchived,
  seedArticles,
  seedBodies,
  seedCards,
  seedJobs,
  seedMembership,
  seedSpaces,
} from "./seed.ts";
import { seedColors } from "./seed-colors.ts";
import type { SeedJob } from "./seed-data.ts";

// The web preview has no library process. This client answers the same calls
// from memory, seeded with the demo library, and pushes the same change events,
// so every store and screen runs unchanged. Nothing persists across reloads.

// `note` is the user's note on an item that is not a note; a card does not carry it. `words` is
// what search also matches that the card does not show: an imported link's tags and note.
type Entry = { card: LibraryCard; body: string; note: string; words?: string };

const measuredColors = new Map(
  Object.entries(seedColors).map(([id, families]) => [id, new Set(families)]),
);

if (typeof window !== "undefined") void initSearchWasm();

const unavailable = (what: string) => Promise.reject(new Error(`${what} needs the desktop app.`));

function matchesSmart(card: LibraryCard, space: Space, note: string) {
  const { query } = space;
  // The preview has no vision vectors, so a photo-subject Space ("Cats") matches
  // images by their words, as the full app does for images it has not analyzed.
  const subjects = smartSpaceSubjects(space);
  if (subjects)
    return (
      card.kind === "image" &&
      mentionsSubject([card.title, card.description, card.ocrText].join(" "), subjects)
    );
  if (query.kind && displayKind(card.kind) !== displayKind(query.kind)) return false;
  return !query.text || haystack(card, "", note).includes(query.text.toLowerCase());
}

function haystack(card: LibraryCard, body = "", note = "") {
  return [card.title, card.description, card.sourceLabel, card.sourceUrl, card.ocrText, body, note]
    .join(" ")
    .toLowerCase();
}

// Plain text, as in the full app: every word, or one of its corrections, must appear, and
// `kind:` is a word too.
function matchesSearch(
  { card, body, note, words: extra = "" }: Entry,
  words: ReadonlyArray<ReadonlyArray<string>>,
) {
  const text = haystack(card, `${body} ${extra}`, note);
  return words.every((choices) => choices.some((word) => text.includes(word)));
}

// As in the full app, a word no card contains stands for its nearest words, and only
// when the exact words matched nothing.
function correctTypos(entries: ReadonlyArray<Entry>, words: ReadonlyArray<string>) {
  const texts = entries.map(({ card, body, note, words = "" }) =>
    haystack(card, `${body} ${words}`, note),
  );
  const docs = new Map<string, number>();
  for (const text of texts)
    for (const term of new Set(text.split(/[^\p{L}]+/u))) docs.set(term, (docs.get(term) ?? 0) + 1);
  const terms = [...docs].map(([term, count]) => ({ term, docs: count }));
  const corrected = words.map((word) =>
    texts.some((text) => text.includes(word)) ? [] : nearestTerms(word, terms),
  );
  if (!corrected.some((choices) => choices.length)) return null;
  return corrected.map((choices, index) => (choices.length ? choices : [words[index]]));
}

function job({ itemId, status, kind, message }: SeedJob, now = Date.now()): Job {
  return {
    id: `job-${itemId}`,
    itemId,
    kind,
    status,
    retryCount: 0,
    maxRetries: 3,
    errorMessage: status === "failed" ? (message ?? null) : null,
    createdAt: now,
    startedAt: status === "pending" ? null : now,
    completedAt: null,
    progressCurrent: 0,
    progressTotal: null,
    progressMessage: status === "processing" ? (message ?? null) : null,
  };
}

// `?empty` opens the preview on an empty library, as a first run does.
const startEmpty = new URLSearchParams(location.search).has("empty");

export function createPreviewClient(): LibraryClient {
  const items = new Map<string, Entry>();
  if (!startEmpty)
    for (const card of [...seedCards, ...seedArchived])
      items.set(card.id, { card, body: seedBodies[card.id] ?? "", note: "" });
  let spaces: Space[] = startEmpty ? [] : seedSpaces.map((space) => ({ ...space }));
  const membership = new Map(
    startEmpty ? [] : Object.entries(seedMembership).map(([id, ids]) => [id, new Set(ids)]),
  );
  // Items added as samples, until they are removed, saved again or written in.
  const samples = new Set<string>();
  const exclusions = new Map<string, Set<string>>();
  const deletedSpaces = new Map<
    string,
    { space: Space; members?: Set<string>; excluded?: Set<string> }
  >();
  const jobs = new Map<string, Job>(
    (startEmpty ? [] : seedJobs).map((seed) => [
      seed.itemId,
      job(seed, items.get(seed.itemId)?.card.createdAt),
    ]),
  );
  let searchEpoch = 1;
  let syncedSearchEpoch = 0;
  let wasmSearch: WasmDemoSearchIndex | null = null;
  let wasmSearchEntries: Entry[] = [];

  const syncWasmSearch = (entries: Entry[]): WasmDemoSearchIndex | null => {
    wasmSearch ??= WasmDemoSearchIndex.tryCreate();
    if (!wasmSearch) return null;
    if (syncedSearchEpoch !== searchEpoch || wasmSearchEntries.length !== entries.length) {
      wasmSearch.clear();
      for (let i = 0; i < entries.length; i++) {
        const entry = entries[i]!;
        wasmSearch.upsert(
          i,
          i,
          entry.card.title ?? "",
          haystack(entry.card, `${entry.body} ${entry.words ?? ""}`, entry.note),
        );
      }
      wasmSearchEntries = entries;
      syncedSearchEpoch = searchEpoch;
    }
    return wasmSearch;
  };

  const listeners = new Set<(change: LibraryChange) => void>();
  const emit = (change: LibraryChange) => {
    searchEpoch += 1;
    // Delivered after the call that caused it resolves, as over a real port.
    queueMicrotask(() => {
      for (const listener of listeners) listener(change);
    });
  };

  const ordered = (archived: boolean) =>
    [...items.values()]
      .filter((entry) => entry.card.archived === archived)
      .sort((a, b) => b.card.updatedAt - a.card.updatedAt || b.card.createdAt - a.card.createdAt);

  // What an imported link's item carries beyond its card: where it came from, its tags and note.
  const importedLinks = new Map<string, Record<string, unknown>>();
  let lastImport: { batch: string; from: string; at: number } | null = null;
  const importedBatch = (batch: string) => {
    const untouched: string[] = [];
    let kept = 0;
    for (const [id, imported] of importedLinks) {
      if (imported.batch !== batch) continue;
      const card = items.get(id)?.card;
      if (!card) continue;
      const filed = [...membership.values()].some((members) => members.has(id));
      if (card.archived || filed || card.updatedAt > Number(imported.at)) kept++;
      else untouched.push(id);
    }
    return { untouched, kept };
  };
  const detail = ({ card, body, note }: Entry): ItemRecord => ({
    ...card,
    body,
    bodyFormat: "md",
    note,
    metadata: importedLinks.has(card.id)
      ? { ...card.metadata, imported: importedLinks.get(card.id) }
      : { ...card.metadata },
    hasArticleContent: card.id in seedArticles,
  });

  const spaceMembers = (spaceId: string) => {
    const space = spaces.find((candidate) => candidate.id === spaceId);
    if (!space) throw new Error("That Space no longer exists.");
    const active = ordered(false).map((entry) => entry.card);
    if (space.kind === "regular") {
      const ids = membership.get(space.id) ?? new Set();
      return active.filter((card) => ids.has(card.id));
    }
    return active.filter(
      (card) =>
        !exclusions.get(spaceId)?.has(card.id) &&
        matchesSmart(card, space, items.get(card.id)?.note ?? ""),
    );
  };

  const withCounts = () =>
    spaces.map((space) =>
      space.kind === "regular"
        ? { ...space, itemCount: membership.get(space.id)?.size ?? 0 }
        : space,
    );

  const write = (card: LibraryCard, body = "", note = items.get(card.id)?.note ?? "") => {
    const entry = {
      card: { ...card, updatedAt: Date.now() },
      body,
      note,
      words: items.get(card.id)?.words,
    };
    items.set(card.id, entry);
    emit({ _tag: "ItemsChanged", ids: [card.id] });
    return entry;
  };
  const created = (card: LibraryCard, body = "") => detail(write(card, body));
  const markSample = <T extends { id: string }>(sample: boolean | undefined, item: T) => {
    if (sample) samples.add(item.id);
    return item;
  };
  // A page or file saved again answers the active item it repeats; text captures also
  // restore an archived repeat. The preview cannot decode images, so only identical bytes match a file.
  const fileHashes = new Map<string, string>();
  const repeated = (found: Entry | undefined) =>
    found && !found.card.archived ? { ...detail(found), existing: true } : null;
  const repeatedText = (found: Entry | undefined, sample: boolean | undefined) => {
    if (!found) return null;
    if (!sample) samples.delete(found.card.id);
    if (found.card.archived) write({ ...found.card, archived: false }, found.body);
    return { ...detail(items.get(found.card.id) ?? found), existing: true };
  };
  const normalizedSource = (value: string | null | undefined) => {
    if (!value?.trim()) return null;
    const url = new URL(value.trim());
    if (url.protocol !== "http:" && url.protocol !== "https:") throw new Error("not a web URL");
    url.hash = "";
    return url.toString();
  };

  const fresh = (
    kind: string,
    fields: Partial<LibraryCard>,
    metadata: LibraryCard["metadata"] = {},
  ) =>
    ({
      id: crypto.randomUUID(),
      kind,
      title: null,
      description: null,
      sourceUrl: null,
      sourceLabel: null,
      localAssetPath: null,
      thumbnailPath: null,
      ocrText: "",
      createdAt: Date.now(),
      updatedAt: Date.now(),
      archived: false,
      hasArticleContent: false,
      ...fields,
      metadata,
    }) satisfies LibraryCard;

  const page = (
    scope: { _tag?: CardScope["_tag"]; spaceId?: string },
    cursor: string | null,
    limit: number,
  ) => {
    const all = scope.spaceId
      ? spaceMembers(scope.spaceId)
      : ordered(scope._tag === "Archived").map((entry) => entry.card);
    const start = cursor ? Number(cursor) : 0;
    const cards = all.slice(start, start + limit);
    const end = start + cards.length;
    return { cards, next: end < all.length ? String(end) : null, total: all.length };
  };

  const entry = (id: string) => {
    const found = items.get(id);
    if (!found) throw new Error("That item is no longer in the library.");
    return found;
  };

  const spaceById = (id: string) => {
    const found = spaces.find((space) => space.id === id);
    if (!found) throw new Error("That Space no longer exists.");
    return found;
  };

  const touchSpaces = <T>(result: T) => {
    emit({ _tag: "SpacesChanged" });
    return result;
  };

  return {
    status: async () => ({
      databasePath: "preview",
      fts5Enabled: false,
      schemaVersion: 0,
      searchIndexing: false,
      itemCount: ordered(false).length,
    }),
    kindCounts: async () => {
      const totals = new Map<ItemKind, number>();
      for (const { card } of ordered(false)) {
        const { kind } = toCardView(card);
        totals.set(kind, (totals.get(kind) ?? 0) + 1);
      }
      return ITEM_KINDS.flatMap((kind) => {
        const count = totals.get(kind);
        return count ? [{ kind, count }] : [];
      }).sort((a, b) => b.count - a.count);
    },
    cards: async ({ scope, cursor, limit }) => page(scope, cursor, limit),
    cardsById: async ({ ids }) =>
      ids.flatMap((id) => {
        const found = items.get(id);
        return found ? [found.card] : [];
      }),
    item: async ({ id }) => {
      const found = items.get(id);
      return found ? detail(found) : null;
    },
    itemContent: async ({ id }) => ({ id, body: entry(id).body, bodyFormat: "md" }),
    articleHtml: async ({ id }) => seedArticles[id] ?? null,
    search: async ({ query, limit, instant }) => {
      const { families, rest } = colorQuery(query);
      // As in the full app, a keystroke's search skips color queries and stops at a screenful.
      if (instant && families.length) return [];
      const cap = instant ? Math.min(limit, instantSearchLimit) : limit;
      const entries = ordered(false);
      const rawQuery = (rest || query).trim();
      const index = syncWasmSearch(entries);
      let found: Entry[];
      if (index) {
        const slots = index.search(rawQuery, entries.length);
        found = Array.from(slots, (slot) => entries[slot]!).filter(Boolean);
      } else {
        const words = rawQuery.toLowerCase().split(/\s+/u).filter(Boolean);
        found = entries.filter((found) =>
          matchesSearch(
            found,
            words.map((word) => [word]),
          ),
        );
        const corrected = found.length ? null : correctTypos(entries, words);
        if (corrected) found = entries.filter((found) => matchesSearch(found, corrected));
        // As in the full app, titles that hold the words as typed come first.
        const phrase = words.join(" ");
        const titled = ({ card }: Entry) => (card.title ?? "").toLowerCase().includes(phrase);
        found = [...found.filter(titled), ...found.filter((found) => !titled(found))];
      }
      if (!families.length) return found.map((found) => found.card).slice(0, cap);
      const shown = rest
        ? []
        : entries.filter(({ card }) =>
            families.some((family) => measuredColors.get(card.id)?.has(family)),
          );
      const cards = new Set([...found, ...shown].map((found) => found.card));
      return rankByColor([...cards], families, measuredColors).slice(0, cap);
    },
    similar: async () => [],
    shuffle: async ({ spaceId, limit }) => {
      const pool = spaceId ? spaceMembers(spaceId) : ordered(false).map((entry) => entry.card);
      for (let index = pool.length - 1; index > 0; index--) {
        const other = Math.floor(Math.random() * (index + 1));
        [pool[index], pool[other]] = [pool[other], pool[index]];
      }
      return pool.slice(0, Math.max(0, Math.min(100, Math.trunc(limit) || 20)));
    },

    createNote: async ({ title, body, metadata, sample }) => {
      if (!body.trim()) throw new Error("note body cannot be empty");
      const same = repeatedText(
        [...items.values()].find((found) => found.card.kind === "note" && found.body === body),
        sample,
      );
      if (same) return same;
      const firstLine = body.split("\n").find((line) => line.trim()) ?? "";
      return {
        ...markSample(
          sample,
          created(
            fresh(
              "note",
              {
                title: title?.trim() || firstLine.replace(/^#+\s*/u, "").slice(0, 80) || null,
                description: markdownToPlainText(body),
                sourceLabel: "Quick note",
              },
              { ...metadata },
            ),
            body,
          ),
        ),
        existing: false,
      };
    },
    createQuote: async ({ body, attribution, sourceUrl, metadata, sample }) => {
      const text = body.trim();
      if (!text) throw new Error("quote text cannot be empty");
      const normalized = normalizedSource(sourceUrl);
      const same = repeatedText(
        [...items.values()].find((found) => {
          const existingText = found.body.trim() || found.card.title?.trim() || "";
          if (found.card.kind !== "quote" || existingText !== text) return false;
          try {
            return normalizedSource(found.card.sourceUrl) === normalized;
          } catch {
            return false;
          }
        }),
        sample,
      );
      if (same) return same;
      return {
        ...markSample(
          sample,
          created(
            fresh(
              "quote",
              { title: text, description: attribution ?? null, sourceUrl: normalized },
              { ...metadata },
            ),
            text,
          ),
        ),
        existing: false,
      };
    },
    captureUrl: async ({ sourceUrl, title }) => {
      const url = new URL(sourceUrl);
      const key = urlKey(sourceUrl);
      const savedPage = [...items.values()].find(
        ({ card }) =>
          !card.archived &&
          card.kind !== "note" &&
          card.kind !== "quote" &&
          urlKey(card.sourceUrl ?? "") === key,
      );
      return (
        repeated(savedPage) ?? {
          ...created(
            fresh("url", {
              title: title ?? url.hostname,
              sourceUrl: url.toString(),
              sourceLabel: url.hostname.replace(/^www\./u, ""),
            }),
          ),
          existing: false,
        }
      );
    },
    saveScreenshot: () => unavailable("Screenshot auto-import"),
    saveFile: async ({ fileName, mimeType, bytes, sample }) => {
      const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", new Uint8Array(bytes)));
      const hash = Array.from(digest, (byte) => byte.toString(16).padStart(2, "0")).join("");
      const same = repeated(items.get(fileHashes.get(hash) ?? ""));
      if (same && !sample) samples.delete(same.id);
      if (same) return same;
      const type = mimeType ?? "";
      const kind = type.startsWith("image/")
        ? "image"
        : type === "application/pdf"
          ? "pdf"
          : type.startsWith("video/")
            ? "video"
            : type === "application/epub+zip" || /\.epub$/iu.test(fileName)
              ? "book"
              : "file";
      const url = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type }));
      const size =
        kind === "image"
          ? await new Promise<{ width: number; height: number } | null>((resolve) => {
              const image = new Image();
              image.onload = () =>
                resolve({ width: image.naturalWidth, height: image.naturalHeight });
              image.onerror = () => resolve(null);
              image.src = url;
            })
          : null;
      const saved = created(
        fresh(
          kind,
          {
            title: fileName,
            sourceLabel: type || null,
            localAssetPath: url,
            thumbnailPath: kind === "image" ? url : null,
          },
          {
            fileSizeBytes: bytes.byteLength,
            ...(size ? { mediaWidth: size.width, mediaHeight: size.height } : {}),
          },
        ),
      );
      fileHashes.set(hash, saved.id);
      return { ...markSample(sample, saved), existing: false };
    },
    updateItem: async ({ id, title, description, body, note, sourceUrl, metadataPatch }) => {
      const found = entry(id);
      if (title != null || description != null || body != null) samples.delete(id);
      if (note != null && found.card.kind === "note")
        throw new Error("a note keeps its words in its body");
      const card: LibraryCard = {
        ...found.card,
        title: title ?? found.card.title,
        description:
          description ?? (body == null ? found.card.description : markdownToPlainText(body)),
        sourceUrl: sourceUrl ?? found.card.sourceUrl,
        metadata: { ...found.card.metadata, ...metadataPatch },
      };
      return write(card, body ?? found.body, note ?? found.note).card;
    },
    setArchived: async ({ id, archived }) =>
      write({ ...entry(id).card, archived }, entry(id).body).card,
    setArchivedMany: async ({ ids, archived }) => {
      const moved = [...new Set(ids)].flatMap((id) => {
        const found = items.get(id);
        if (!found || found.card.archived === archived) return [];
        const card = { ...found.card, archived, updatedAt: Date.now() };
        items.set(id, { card, body: found.body, note: found.note });
        return [card];
      });
      if (moved.length > 0) emit({ _tag: "ItemsChanged", ids: moved.map((card) => card.id) });
      return moved;
    },
    deleteItem: async ({ id }) => {
      items.delete(id);
      samples.delete(id);
      for (const ids of membership.values()) ids.delete(id);
      emit({ _tag: "ItemsRemoved", ids: [id] });
    },
    deleteArchived: async () => {
      const ids = [...items.values()]
        .filter((found) => found.card.archived)
        .map((found) => found.card.id);
      for (const id of ids) items.delete(id);
      for (const members of membership.values()) for (const id of ids) members.delete(id);
      for (const id of ids) samples.delete(id);
      emit({ _tag: "ItemsRemoved", ids });
      return ids;
    },
    sampleCount: async () => samples.size,
    removeSamples: async () => {
      const ids = [...samples];
      samples.clear();
      for (const id of ids) items.delete(id);
      for (const members of membership.values()) for (const id of ids) members.delete(id);
      emit({ _tag: "ItemsRemoved", ids });
      return ids;
    },

    spaces: async () => withCounts(),
    createSpace: async ({ name, color, query, kind }) => {
      const space: Space = {
        id: crypto.randomUUID(),
        name,
        color: color ?? "blue",
        query: query ?? {},
        kind: kind ?? "smart",
        position: Math.max(0, ...spaces.map((candidate) => candidate.position)) + 1,
        createdAt: Date.now(),
        updatedAt: Date.now(),
      };
      spaces = [...spaces, space];
      return touchSpaces(space);
    },
    updateSpace: async ({ id, name, color, query, position }) => {
      const current = spaceById(id);
      const updated: Space = {
        ...current,
        name: name ?? current.name,
        color: color ?? current.color,
        query: query ?? current.query,
        position: position ?? current.position,
        updatedAt: Date.now(),
      };
      spaces = spaces.map((space) => (space.id === id ? updated : space));
      return touchSpaces(updated);
    },
    deleteSpace: async ({ id }) => {
      const space = spaceById(id);
      deletedSpaces.set(id, { space, members: membership.get(id), excluded: exclusions.get(id) });
      spaces = spaces.filter((candidate) => candidate.id !== id);
      membership.delete(id);
      exclusions.delete(id);
      touchSpaces(undefined);
    },
    restoreSpace: async ({ id }) => {
      const saved = deletedSpaces.get(id);
      if (!saved) throw new Error("That Space no longer exists.");
      deletedSpaces.delete(id);
      const taken = spaces.some((space) => space.position === saved.space.position);
      const position = taken
        ? Math.max(...spaces.map((space) => space.position)) + 1
        : saved.space.position;
      spaces = [...spaces, { ...saved.space, position }];
      if (saved.members) membership.set(id, saved.members);
      if (saved.excluded) exclusions.set(id, saved.excluded);
      return touchSpaces(withCounts());
    },
    swapSpaces: async ({ firstId, secondId }) => {
      const first = spaceById(firstId);
      const second = spaceById(secondId);
      spaces = spaces.map((space) =>
        space.id === first.id
          ? { ...space, position: second.position }
          : space.id === second.id
            ? { ...space, position: first.position }
            : space,
      );
      return touchSpaces(withCounts());
    },
    addToSpace: async ({ spaceId, itemId }) => {
      const space = spaceById(spaceId);
      entry(itemId);
      exclusions.get(spaceId)?.delete(itemId);
      if (space.kind === "regular")
        membership.set(spaceId, new Set([...(membership.get(spaceId) ?? []), itemId]));
      touchSpaces(undefined);
    },
    removeFromSpace: async ({ spaceId, itemId }) => {
      const space = spaceById(spaceId);
      entry(itemId);
      if (space.kind === "regular") membership.get(spaceId)?.delete(itemId);
      else exclusions.set(spaceId, new Set([...(exclusions.get(spaceId) ?? []), itemId]));
      touchSpaces(undefined);
    },
    addManyToSpace: async ({ spaceId, itemIds }) => {
      const space = spaceById(spaceId);
      const changed = [...new Set(itemIds)].filter((id) => {
        if (!items.has(id)) return false;
        const allowed = exclusions.get(spaceId)?.delete(id) ?? false;
        if (space.kind !== "regular") return allowed;
        const members = membership.get(spaceId) ?? new Set<string>();
        membership.set(spaceId, members);
        if (members.has(id)) return false;
        members.add(id);
        return true;
      });
      return changed.length > 0 ? touchSpaces(changed) : changed;
    },
    removeManyFromSpace: async ({ spaceId, itemIds }) => {
      const space = spaceById(spaceId);
      const changed = [...new Set(itemIds)].filter((id) => {
        if (!items.has(id)) return false;
        if (space.kind === "regular") return membership.get(spaceId)?.delete(id) ?? false;
        const excluded = exclusions.get(spaceId) ?? new Set<string>();
        exclusions.set(spaceId, excluded);
        if (excluded.has(id)) return false;
        excluded.add(id);
        return true;
      });
      return changed.length > 0 ? touchSpaces(changed) : changed;
    },
    itemSpaceExclusions: async ({ itemId }) =>
      [...exclusions].filter(([, ids]) => ids.has(itemId)).map(([id]) => id),
    itemSpaces: async ({ itemId }) =>
      [...membership.entries()].filter(([, ids]) => ids.has(itemId)).map(([id]) => id),

    jobsFor: async ({ itemIds }) =>
      itemIds.flatMap((id) => {
        const found = jobs.get(id);
        return found ? [found] : [];
      }),
    activeJobs: async () =>
      [...jobs.values()].filter((job) => job.status === "pending" || job.status === "processing")
        .length,
    waitForIdleJobs: () => unavailable("Waiting for background jobs"),
    retryJob: async ({ jobId }) => {
      const found = [...jobs.values()].find((candidate) => candidate.id === jobId);
      if (!found) return false;
      jobs.delete(found.itemId);
      emit({ _tag: "JobsChanged", itemIds: [found.itemId] });
      return true;
    },
    runOcr: () => unavailable("Reading text from images"),
    exportLibrary: () => unavailable("Exporting the library"),
    importLibrary: () => unavailable("Importing a library"),
    // Like the library: one link card per new page, dated when it was saved, at the top now.
    importLinks: async ({ from, links, dryRun }) => {
      const held = new Set(
        [...items.values()].flatMap(({ card }) =>
          card.kind === "note" || card.kind === "quote" ? [] : (urlKey(card.sourceUrl ?? "") ?? []),
        ),
      );
      const now = Date.now();
      const batch = crypto.randomUUID();
      let existing = 0;
      let rejected = 0;
      const added: (Entry & { imported: Record<string, unknown> })[] = [];
      for (const link of links) {
        const url = normalizeHttpUrl(link.url);
        const key = url && urlKey(url);
        if (!url || !key) rejected++;
        else if (held.has(key)) existing++;
        else {
          held.add(key);
          const host = new URL(url).hostname;
          const card = fresh("url", {
            title: link.title ?? host,
            sourceUrl: url,
            sourceLabel: host.replace(/^www\./u, ""),
            createdAt: link.savedAt && link.savedAt <= now ? link.savedAt : now,
            updatedAt: now,
          });
          const { tags = [], folder = [], note } = link;
          added.push({
            card,
            body: "",
            note: "",
            words: [...tags, ...folder, note ?? ""].join(" "),
            imported: { from, batch, at: now, tags, folder, note },
          });
        }
      }
      if (!dryRun && added.length > 0) {
        for (const { card, words, imported } of added) {
          items.set(card.id, { card, body: "", note: "", words });
          importedLinks.set(card.id, imported);
        }
        lastImport = { batch, from, at: now };
        emit({ _tag: "LibraryReplaced" });
      }
      const batchId = dryRun || added.length === 0 ? null : batch;
      return { batch: batchId, added: added.length, existing, rejected };
    },
    // As the library does: links the user renamed, archived or filed since the import stay.
    undoLinkImport: async ({ batch }) => {
      const { untouched, kept } = importedBatch(batch);
      for (const id of untouched) {
        items.delete(id);
        importedLinks.delete(id);
      }
      for (const members of membership.values()) for (const id of untouched) members.delete(id);
      if (lastImport?.batch === batch) lastImport = null;
      emit({ _tag: "ItemsRemoved", ids: untouched });
      return { removed: untouched, kept };
    },
    lastLinkImport: async () => {
      if (!lastImport) return null;
      const { untouched, kept } = importedBatch(lastImport.batch);
      return untouched.length === 0
        ? null
        : { ...lastImport, importedAt: lastImport.at, count: untouched.length, kept };
    },
    lastExport: async () => null,
    librarySize: async () => 0,
    onboardingCompleted: async () => true,
    completeOnboarding: async () => {},
    webAccess: () => unavailable("Web access"),
    setWebAccess: () => unavailable("Web access"),
    resetWebAccess: () => unavailable("Web access"),
    agentAccess: () => unavailable("AI tools"),
    setAgentAccess: () => unavailable("AI tools"),

    changes: (onValue) => {
      listeners.add(onValue);
      return () => void listeners.delete(onValue);
    },
  };
}
