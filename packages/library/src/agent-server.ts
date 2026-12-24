import type { ItemDetail, LibraryCard, LibraryChange } from "@inkling/contracts";
import {
  AgentError,
  type AgentFile,
  type AgentItemSummary,
  agentPageLimit,
  AgentRpcs,
  agentTextPage,
} from "@inkling/contracts/agent";
import { itemKind } from "@inkling/ingestion/item-kind";
import { tryParseHttpUrl } from "@inkling/ingestion/url";
import { Effect, Predicate } from "effect";
import { readFile, stat } from "node:fs/promises";
import { basename, extname } from "node:path";
import type { AgentAccessStore } from "./agent-access.ts";
import { type CaptureOutcome, captureOutcomeChanges } from "./storage/capture-outcome.ts";
import { errorMessage } from "./storage/errors.ts";
import { Library } from "./storage/library.ts";
import { xPostOf } from "./storage/rows.ts";

// Far more than a person's own tools ask, and few enough that a runaway one cannot drain the
// library or keep the computer busy.
const readsPerMinute = 240;
const savesPerMinute = 30;
const excerptLength = 300;
// An image this small stands in for a thumbnail that is not made yet.
const maxStandInBytes = 5 * 1024 * 1024;
// As base64 a file must still fit one message on the service's socket, which is 256 MB at most.
const maxFileBytes = 150 * 1024 * 1024;

const imageTypes: Record<string, string> = {
  ".gif": "image/gif",
  ".jpeg": "image/jpeg",
  ".jpg": "image/jpeg",
  ".png": "image/png",
  ".webp": "image/webp",
};

const switchedOff = {
  read: "Reading is switched off. The user can turn on “Let AI tools read your library” in inkling’s Settings, under AI tools.",
  save: "Saving is switched off. The user can turn on “Let AI tools save to your library” in inkling’s Settings, under AI tools.",
};

const clip = (value: string, length: number) =>
  value.length <= length ? value : `${value.slice(0, length).replace(/[\uD800-\uDBFF]$/u, "")}…`;

function summary(
  card: Pick<
    LibraryCard | ItemDetail,
    "id" | "kind" | "title" | "sourceUrl" | "description" | "ocrText" | "metadata" | "createdAt"
  >,
): AgentItemSummary {
  return {
    id: card.id,
    kind: itemKind(card.kind, card.sourceUrl, Boolean(xPostOf(card.metadata))),
    title: clip((card.title ?? "").trim(), excerptLength),
    url: card.sourceUrl,
    excerpt: clip((card.description || card.ocrText || "").trim(), excerptLength),
    savedAt: card.createdAt,
  };
}

/** An item's own words as plain text, a note's as its markdown. Never the article's HTML. */
function wordsOf(item: ItemDetail) {
  const metadata = item.metadata;
  const string = (value: unknown) => (typeof value === "string" ? value.trim() : "");
  if (item.kind === "quote") return string(metadata.quoteText) || string(item.title);
  const body = item.body.trim();
  const parts = [
    body,
    ...(body ? [] : [string(metadata.text), string(metadata.extractedText)]),
    item.ocrText.trim(),
  ];
  return [...new Set(parts.filter(Boolean))].join("\n\n") || string(item.description);
}

/** At most one page of `text`, without cutting a character in half. */
function textPage(text: string, offset: number) {
  const start = Math.min(Math.max(0, Math.trunc(offset) || 0), text.length);
  let end = Math.min(start + agentTextPage, text.length);
  if (end < text.length && /[\uD800-\uDBFF]/u.test(text[end - 1])) end--;
  return {
    text: text.slice(start, end),
    textOffset: start,
    textLength: text.length,
    nextTextOffset: end < text.length ? end : null,
  };
}

const pageSize = (limit: number | undefined) =>
  Math.min(Math.max(1, Math.trunc(limit ?? 20) || 20), agentPageLimit);

function rateLimit(perMinute: number) {
  let taken: number[] = [];
  return () => {
    const now = Date.now();
    taken = taken.filter((at) => now - at < 60_000);
    if (taken.length >= perMinute) return false;
    taken.push(now);
    return true;
  };
}

const failure = (reason: AgentError["reason"], message: string) =>
  new AgentError({ reason, message });
const notFound = (what: string) => failure("not-found", what);

/** A storage message says what was wrong with the request. Others can name files, so are not sent. */
function agentFailure(cause: unknown) {
  if (cause instanceof AgentError) return cause;
  return failure(
    "failed",
    Predicate.isTagged(cause, "StorageError")
      ? errorMessage(cause)
      : "inkling couldn’t do that. Open inkling to check the library.",
  );
}

export function agentHandlers<SearchError, SearchServices, IdsError, IdsServices>({
  access,
  search,
  spaceItemIds,
  publish,
}: {
  access: AgentAccessStore;
  /** The app's own search, over `only` when it is given. */
  search: (
    library: Library["Service"],
    query: string,
    limit: number,
    only: ReadonlyArray<string> | null,
  ) => Effect.Effect<ReadonlyArray<LibraryCard>, SearchError, SearchServices>;
  spaceItemIds: (
    library: Library["Service"],
    spaceId: string,
  ) => Effect.Effect<ReadonlyArray<string>, IdsError, IdsServices>;
  publish: (change: LibraryChange) => Effect.Effect<unknown>;
}) {
  const takeRead = rateLimit(readsPerMinute);
  const takeSave = rateLimit(savesPerMinute);

  // Every handler goes through here, so none can forget its switch.
  const guarded = <A, E, R>(
    needs: "read" | "save",
    effect: Effect.Effect<A, E, R>,
  ): Effect.Effect<A, AgentError, R> =>
    Effect.suspend(() => {
      if (!access.current()[needs]) return Effect.fail(failure(`${needs}-off`, switchedOff[needs]));
      if (!(needs === "read" ? takeRead : takeSave)())
        return Effect.fail(failure("busy", "Too many requests in a minute. Wait and try again."));
      return Effect.mapError(effect, agentFailure);
    });
  const reading = <A, E, R>(effect: Effect.Effect<A, E, R>) => guarded("read", effect);

  return AgentRpcs.toLayer(
    Effect.gen(function* () {
      const library = yield* Library;

      // The Trash is not part of the library an AI tool sees.
      const shownItem = (id: string) =>
        library
          .getItem(id)
          .pipe(
            Effect.flatMap((item) =>
              item && !item.archived
                ? Effect.succeed(item)
                : Effect.fail(notFound("No item has that id.")),
            ),
          );

      // Kind and save time are sorted out from light rows, and a Space narrows the ids first.
      const filtered = Effect.fnUntraced(function* (filters: {
        kind?: AgentItemSummary["kind"];
        spaceId?: string;
        since?: number;
        until?: number;
      }) {
        const { kind, spaceId, since, until } = filters;
        const ids = spaceId == null ? null : yield* spaceItemIds(library, spaceId);
        if (kind == null && since == null && until == null) return ids;
        return yield* library.narrowIds({ kind, ids, since, until });
      });

      const save = <E, R>(effect: Effect.Effect<CaptureOutcome, E, R>) =>
        guarded(
          "save",
          effect.pipe(
            Effect.tap((outcome) =>
              Effect.forEach(captureOutcomeChanges(outcome), publish, { discard: true }),
            ),
            Effect.map((outcome) => ({ id: outcome.id, status: outcome._tag })),
          ),
        );

      const readAsset = Effect.fnUntraced(function* (
        assetPath: string,
        limit: number,
        mimeType?: string,
      ) {
        const path = yield* library.resolveAssetPath(assetPath);
        const info = yield* Effect.tryPromise(() => stat(path));
        if (info.size > limit) return yield* notFound("That file is too large to send.");
        const bytes = yield* Effect.tryPromise(() => readFile(path));
        return {
          fileName: basename(path),
          mimeType:
            mimeType || imageTypes[extname(path).toLowerCase()] || "application/octet-stream",
          bytes: new Uint8Array(bytes),
        } satisfies AgentFile;
      });

      return {
        agentSearch: ({ query, limit, ...filters }) =>
          reading(
            Effect.gen(function* () {
              if (!query.trim()) return { items: [] };
              const only = yield* filtered(filters);
              const cards = yield* search(library, query, pageSize(limit), only);
              // Color and photo matches are found apart from the text, so are narrowed here.
              const kept = only && new Set(only);
              return {
                items: cards.filter((card) => !kept || kept.has(card.id)).map(summary),
              };
            }),
          ),
        agentList: ({ cursor, limit, kind, spaceId, since, until }) =>
          reading(
            Effect.gen(function* () {
              const ids = spaceId == null ? null : yield* spaceItemIds(library, spaceId);
              const page = yield* library.browseCards({
                kind,
                ids,
                since,
                until,
                cursor,
                limit: pageSize(limit),
              });
              return { items: page.cards.map(summary), next: page.next };
            }),
          ),
        agentItem: ({ id, textOffset }) =>
          reading(
            Effect.gen(function* () {
              const item = yield* shownItem(id);
              const spaceIds = new Set(yield* library.listItemSpaces(id));
              const spaces = yield* library.listSpaces();
              const attribution = item.metadata.attribution;
              return {
                ...summary(item),
                note: item.note,
                ...textPage(wordsOf(item), textOffset ?? 0),
                attribution: typeof attribution === "string" ? attribution : null,
                spaces: spaces.filter((space) => spaceIds.has(space.id)).map((space) => space.name),
                file: item.localAssetPath ? { name: basename(item.localAssetPath) } : null,
                hasImage: Boolean(item.thumbnailPath) || item.kind === "image",
              };
            }),
          ),
        agentImage: ({ id }) =>
          reading(
            Effect.gen(function* () {
              const item = yield* shownItem(id);
              const lead = item.metadata.leadImagePath;
              const picture = item.thumbnailPath || (typeof lead === "string" ? lead : "");
              if (picture) return yield* readAsset(picture, maxStandInBytes);
              const original = item.kind === "image" ? item.localAssetPath : null;
              if (original && imageTypes[extname(original).toLowerCase()])
                return yield* readAsset(original, maxStandInBytes);
              return yield* notFound("That item has no picture yet.");
            }),
          ),
        agentFile: ({ id }) =>
          reading(
            Effect.gen(function* () {
              const item = yield* shownItem(id);
              if (!item.localAssetPath) return yield* notFound("That item keeps no file.");
              const mimeType = item.metadata.mimeType;
              return yield* readAsset(
                item.localAssetPath,
                maxFileBytes,
                typeof mimeType === "string" ? mimeType : undefined,
              );
            }),
          ),
        agentSpaces: () =>
          reading(
            library.listSpaces().pipe(
              Effect.map((spaces) =>
                spaces.map((space) => ({
                  id: space.id,
                  name: space.name,
                  smart: space.kind !== "regular",
                  itemCount: space.kind === "regular" ? (space.itemCount ?? 0) : null,
                })),
              ),
            ),
          ),
        agentSaveLink: ({ url, title }) =>
          save(
            Effect.gen(function* () {
              // The same rule as a link from a web page: an AI tool may have read it from one, so
              // it must not make inkling fetch a device on the user's network.
              const address = URL.canParse(url.trim()) ? tryParseHttpUrl(url) : null;
              if (!address)
                return yield* failure(
                  "failed",
                  "Give a full http or https address of a public website.",
                );
              return yield* library.captureUrl({
                sourceUrl: address.toString(),
                title,
                captureSource: "agent",
              });
            }),
          ),
        agentSaveNote: ({ text, title }) => save(library.createNote({ body: text, title })),
        agentSaveQuote: ({ text, attribution, url }) =>
          save(library.createQuote({ body: text, attribution, sourceUrl: url })),
        agentSaveFile: ({ fileName, bytes }) => save(library.saveFile({ fileName, bytes })),
      };
    }),
  );
}
