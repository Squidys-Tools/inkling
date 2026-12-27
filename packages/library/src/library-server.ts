import {
  type ItemDetail,
  type ItemRecord,
  LibraryRpcs,
  type LibraryChange,
  WebLibraryRpcs,
} from "@inkling/contracts";
import type { AgentAccess } from "@inkling/contracts/agent";
import { AgentRpcs } from "@inkling/contracts/agent";
import { instantSearchLimit } from "@inkling/contracts/search";
import { log } from "@inkling/rpc-electron/log";
import { colorQuery } from "@inkling/ingestion/colors";
import { smartSpaceSubjects } from "@inkling/ingestion/photo-subjects";
import type { PortSource } from "@inkling/rpc-electron/server";
import { Effect, Layer, PubSub, Stream } from "effect";
import { RpcSerialization, RpcServer } from "effect/rpc";
import { SocketServer } from "effect/socket/SocketServer";
import { join } from "node:path";
import { createAgentAccess } from "./agent-access.ts";
import { agentHandlers } from "./agent-server.ts";
import { prefetchQueryVector, queryVector, warmQueryModel } from "./jobs/query-vector.ts";
import { jobLanesLayer } from "./jobs/runtime.ts";
import {
  captureOutcomeChanges,
  capturedItem,
  type CaptureOutcome,
} from "./storage/capture-outcome.ts";
import { makeSubjectVectors } from "./jobs/subject-vectors.ts";
import { layerPorts } from "./jobs/worker-client.ts";
import { createLibrarySizeCache } from "./library-size.ts";
import { logLibraryHealth } from "./library-health.ts";
import { layerRequestLog, requestFailure, RequestLog } from "./request-log.ts";
import { JobQueue } from "./storage/jobs.ts";
import { Library, libraryLayer } from "./storage/library.ts";
import { cardItem } from "./storage/rows.ts";
import { photoSearchSubjects, supplementPhotoMatches } from "./storage/photo-search.ts";
import { snapshotDatabase } from "./storage/sqlite-snapshot.ts";
import { createWebHost, type WebHostListen } from "./web-host.ts";

/**
 * The library server: the only owner of the SQLite file and the job queue. The
 * desktop's utility process (`process.ts`) serves it to windows and main over
 * Electron ports; a self-hosted one (`serve.ts`) serves it only to browsers.
 */
export async function makeLibraryServer({
  libraryDirectory,
  appVersion,
  rendererDirectory,
  workerPorts,
  desktopProtocol,
  agentProtocol,
  listen,
}: {
  libraryDirectory: string;
  appVersion: string;
  rendererDirectory: string;
  workerPorts: PortSource;
  desktopProtocol?: Layer.Layer<RpcServer.Protocol, unknown>;
  /** Where the user's AI tools and the `inkling` command connect. They reach `AgentRpcs` alone. */
  agentProtocol?: Layer.Layer<RpcServer.Protocol, unknown>;
  listen?: WebHostListen;
}) {
  const databasePath = join(libraryDirectory, "library.sqlite3");
  // Kept beside the database, not in it, so an export never carries the pairing secret.
  const webHost = await createWebHost({
    settingsPath: join(libraryDirectory, "web-access.json"),
    rendererDirectory,
    assetsDirectory: join(libraryDirectory, "assets"),
    listen,
  });
  const agentAccess = await createAgentAccess(join(libraryDirectory, "agent-access.json"));
  const librarySize = createLibrarySizeCache(databasePath, join(libraryDirectory, "assets"));
  const changes = Effect.runSync(PubSub.unbounded<LibraryChange>());
  const publish = (change: LibraryChange) => PubSub.publish(changes, change);

  const { loadSubjectVectors, loadPhotoSearchVectors } = makeSubjectVectors();

  const answer = <A, E, R>(effect: Effect.Effect<A, E, R>) =>
    Effect.mapError(effect, requestFailure);
  const itemChanged = (id: string) => publish({ _tag: "ItemsChanged", ids: [id] });

  // Small writes answer with the card, and the item view gets everything but the
  // article HTML, which only the reader asks for: full content stays off IPC.
  const articleHtml = (item: ItemDetail | null) =>
    typeof item?.metadata.html === "string" && item.metadata.html.trim()
      ? item.metadata.html
      : null;
  const itemRecord = (item: ItemDetail | null): ItemRecord | null =>
    item && {
      ...item,
      metadata: Object.fromEntries(Object.entries(item.metadata).filter(([key]) => key !== "html")),
      hasArticleContent: articleHtml(item) !== null,
    };

  // "red car" searches its text for "car" and ranks red cars first; the embeddings and photo
  // prompts still read the whole query.
  const searchCards = (
    library: Library["Service"],
    query: string,
    limit: number,
    {
      semantic = true,
      only = null,
    }: { semantic?: boolean; only?: ReadonlyArray<string> | null } = {},
  ) => {
    const { families, rest } = colorQuery(query);
    const words = rest || query;
    const visual = photoSearchSubjects(query).length > 0;
    const ranked = queryVector(query).pipe(
      Effect.flatMap((vector) => library.searchItems(words, limit, vector, [], only)),
    );
    const results = !semantic
      ? Effect.forkDetach(
          Effect.all(
            [prefetchQueryVector(query), visual ? loadPhotoSearchVectors(query) : Effect.void],
            { concurrency: 2 },
          ),
        ).pipe(Effect.andThen(library.searchItems(words, limit, null, [], only)))
      : !visual
        ? ranked
        : Effect.all(
            {
              ranked,
              photos: loadPhotoSearchVectors(query).pipe(
                Effect.flatMap((prompts) =>
                  library.searchPhotoSubjects(query, limit, prompts, only),
                ),
              ),
            },
            { concurrency: 2 },
          ).pipe(Effect.map(({ ranked, photos }) => supplementPhotoMatches(ranked, photos, limit)));
    return families.length
      ? results.pipe(
          Effect.flatMap((cards) =>
            library.searchByColor(cards, families, { limit, onlyColors: !rest, only }),
          ),
        )
      : results;
  };

  const agentServerHandlers = agentHandlers({
    access: agentAccess,
    search: (library, query, limit, only) => searchCards(library, query, limit, { only }),
    spaceItemIds: (library, spaceId) =>
      Effect.gen(function* () {
        const space = yield* library.getSpace(spaceId);
        if (space && smartSpaceSubjects(space))
          return yield* library.spaceItemIds(spaceId, null, yield* loadSubjectVectors);
        const vector = yield* queryVector(space?.kind === "smart" ? (space.query.text ?? "") : "");
        return yield* library.spaceItemIds(spaceId, vector);
      }),
    publish,
  });

  const handlers = LibraryRpcs.toLayer(
    Effect.gen(function* () {
      const library = yield* Library;
      const jobs = yield* JobQueue;
      // The first search should not pay for loading the query model.
      yield* Effect.forkDetach(warmQueryModel);
      // Announce every write, so each window refetches that one card.
      const written = <A extends { id: string }, E, R>(effect: Effect.Effect<A, E, R>) =>
        answer(effect).pipe(Effect.tap((item) => itemChanged(item.id)));
      const publishCaptureOutcome = (outcome: CaptureOutcome) =>
        Effect.forEach(captureOutcomeChanges(outcome), publish, { discard: true });
      const captureEvents = <E, R>(effect: Effect.Effect<CaptureOutcome, E, R>) =>
        answer(effect).pipe(Effect.tap(publishCaptureOutcome));
      const captured = <E, R>(effect: Effect.Effect<CaptureOutcome, E, R>) =>
        captureEvents(effect).pipe(Effect.map(capturedItem));

      return {
        status: () =>
          answer(
            Effect.gen(function* () {
              const page = yield* library.cardsPage(false, null, 0);
              return { ...library.status(), itemCount: page.total };
            }),
          ),
        kindCounts: () => answer(library.kindCounts()),
        cards: ({ scope, cursor, limit }) => {
          switch (scope._tag) {
            case "Active":
              return answer(library.cardsPage(false, cursor, limit));
            case "Archived":
              return answer(library.cardsPage(true, cursor, limit));
            case "Space":
              return answer(
                Effect.gen(function* () {
                  const space = yield* library.getSpace(scope.spaceId);
                  if (space && smartSpaceSubjects(space)) {
                    const prompts = yield* loadSubjectVectors;
                    return yield* library.spaceCardsPage(
                      scope.spaceId,
                      cursor,
                      limit,
                      null,
                      prompts,
                    );
                  }
                  const vector = yield* queryVector(
                    space?.kind === "smart" ? (space.query.text ?? "") : "",
                  );
                  return yield* library.spaceCardsPage(scope.spaceId, cursor, limit, vector);
                }),
              );
          }
        },
        cardsById: ({ ids }) => answer(library.getItemCards(ids)),
        item: ({ id }) => answer(Effect.map(library.getItem(id), itemRecord)),
        articleHtml: ({ id }) => answer(Effect.map(library.getItem(id), articleHtml)),
        itemContent: ({ id }) => answer(library.getItemContent(id)),
        search: ({ query, limit, semantic, instant }) => {
          // Sent per keystroke: the FTS tier only. No embedding, photo prompt or color pass.
          if (instant) {
            const { families, rest } = colorQuery(query);
            return answer(
              families.length
                ? Effect.succeed([])
                : library.searchItems(rest || query, Math.min(limit, instantSearchLimit), null),
            );
          }
          return answer(searchCards(library, query, limit, { semantic: semantic !== false }));
        },
        similar: ({ id, by, limit }) => answer(library.searchSimilar(id, by, limit)),
        shuffle: ({ spaceId, limit }) =>
          answer(
            Effect.gen(function* () {
              const space = spaceId == null ? null : yield* library.getSpace(spaceId);
              if (space?.kind !== "smart")
                return yield* library.shuffleCards(spaceId ?? null, limit);
              // A Smart Space draws from the same matches it shows when opened.
              if (smartSpaceSubjects(space))
                return yield* library.shuffleCards(
                  space.id,
                  limit,
                  null,
                  yield* loadSubjectVectors,
                );
              const vector = yield* queryVector(space.query.text ?? "");
              return yield* library.shuffleCards(space.id, limit, vector);
            }),
          ),
        createNote: (input) => captured(library.createNote(input)),
        createQuote: (input) => captured(library.createQuote(input)),
        captureUrl: (input) => captured(library.captureUrl(input)),
        saveFile: (input) => captured(library.saveFile(input)),
        saveScreenshot: (input) =>
          captureEvents(library.saveScreenshotItem(input)).pipe(
            Effect.map((saved) => saved._tag === "created"),
          ),
        updateItem: (input) => written(Effect.map(library.updateItem(input), cardItem)),
        // Archiving or deleting an item changes the counts of the Spaces it is in.
        setArchived: ({ id, archived }) =>
          written(Effect.map(library.archiveItem(id, archived), cardItem)).pipe(
            Effect.tap(() => publish({ _tag: "SpacesChanged" })),
          ),
        setArchivedMany: ({ ids, archived }) =>
          answer(library.archiveItems(ids, archived)).pipe(
            Effect.tap((cards) =>
              cards.length > 0
                ? publish({ _tag: "ItemsChanged", ids: cards.map((card) => card.id) }).pipe(
                    Effect.andThen(publish({ _tag: "SpacesChanged" })),
                  )
                : Effect.void,
            ),
          ),
        deleteItem: ({ id }) =>
          answer(library.deleteItem(id)).pipe(
            Effect.tap(() => publish({ _tag: "ItemsRemoved", ids: [id] })),
            Effect.tap(() => publish({ _tag: "SpacesChanged" })),
          ),
        deleteArchived: () =>
          answer(library.deleteArchived()).pipe(
            Effect.tap((ids) => publish({ _tag: "ItemsRemoved", ids })),
            Effect.tap(() => publish({ _tag: "SpacesChanged" })),
          ),
        sampleCount: () => answer(library.sampleCount()),
        removeSamples: () =>
          answer(library.removeSamples()).pipe(
            Effect.tap((ids) => publish({ _tag: "ItemsRemoved", ids })),
            Effect.tap(() => publish({ _tag: "SpacesChanged" })),
          ),
        spaces: () => answer(library.listSpaces()),
        createSpace: (input) =>
          answer(library.createSpace(input)).pipe(
            Effect.tap(() => publish({ _tag: "SpacesChanged" })),
          ),
        updateSpace: (input) =>
          answer(library.updateSpace(input)).pipe(
            Effect.tap(() => publish({ _tag: "SpacesChanged" })),
          ),
        deleteSpace: ({ id }) =>
          answer(library.deleteSpace(id)).pipe(
            Effect.tap(() => publish({ _tag: "SpacesChanged" })),
          ),
        restoreSpace: ({ id }) =>
          answer(library.restoreSpace(id)).pipe(
            Effect.tap(() => publish({ _tag: "SpacesChanged" })),
          ),
        swapSpaces: ({ firstId, secondId }) =>
          answer(library.swapSpacePositions(firstId, secondId)).pipe(
            Effect.tap(() => publish({ _tag: "SpacesChanged" })),
          ),
        addToSpace: ({ spaceId, itemId }) =>
          answer(library.addSpaceItem(spaceId, itemId)).pipe(
            Effect.tap(() => publish({ _tag: "SpacesChanged" })),
          ),
        removeFromSpace: ({ spaceId, itemId }) =>
          answer(library.removeSpaceItem(spaceId, itemId)).pipe(
            Effect.tap(() => publish({ _tag: "SpacesChanged" })),
          ),
        addManyToSpace: ({ spaceId, itemIds }) =>
          answer(library.addSpaceItems(spaceId, itemIds)).pipe(
            Effect.tap((ids) =>
              ids.length > 0 ? publish({ _tag: "SpacesChanged" }) : Effect.void,
            ),
          ),
        removeManyFromSpace: ({ spaceId, itemIds }) =>
          answer(library.removeSpaceItems(spaceId, itemIds)).pipe(
            Effect.tap((ids) =>
              ids.length > 0 ? publish({ _tag: "SpacesChanged" }) : Effect.void,
            ),
          ),
        itemSpaces: ({ itemId }) => answer(library.listItemSpaces(itemId)),
        itemSpaceExclusions: ({ itemId }) => answer(library.listSpaceExclusions(itemId)),
        jobsFor: ({ itemIds }) => answer(jobs.getForItems(itemIds)),
        activeJobs: () => answer(jobs.countActive()),
        waitForIdleJobs: () => answer(jobs.waitForIdle()),
        retryJob: ({ jobId }) => answer(jobs.retry(jobId)),
        runOcr: ({ itemId }) => answer(jobs.enqueueOcr(itemId)),
        exportLibrary: ({ destination, timezoneOffsetMinutes }) =>
          answer(library.exportLibrary(destination, timezoneOffsetMinutes)).pipe(
            Effect.tap(({ items, assetFiles, skippedAssets }) =>
              Effect.sync(() =>
                log("info", "library exported", {
                  items,
                  files: assetFiles,
                  skippedFiles: skippedAssets,
                }),
              ),
            ),
          ),
        importLibrary: ({ exportDirectory }) =>
          answer(library.importLibrary(exportDirectory)).pipe(
            Effect.tap(({ importedItems, skippedDuplicateItems, assetFiles }) =>
              Effect.sync(() =>
                log("info", "library imported", {
                  items: importedItems,
                  alreadyHere: skippedDuplicateItems,
                  files: assetFiles,
                }),
              ),
            ),
            Effect.tap(() => publish({ _tag: "LibraryReplaced" })),
          ),
        importLinks: (input) =>
          answer(library.importLinks(input)).pipe(
            Effect.tap((report) =>
              report.batch ? publish({ _tag: "LibraryReplaced" }) : Effect.void,
            ),
          ),
        undoLinkImport: ({ batch }) =>
          answer(library.undoLinkImport(batch)).pipe(
            Effect.tap(({ removed }) => publish({ _tag: "ItemsRemoved", ids: removed })),
            Effect.tap(() => publish({ _tag: "SpacesChanged" })),
          ),
        lastLinkImport: () => answer(library.lastLinkImport()),
        lastExport: () => answer(library.getLastExport()),
        librarySize: ({ refresh }) =>
          answer(Effect.tryPromise(() => librarySize.get({ refresh }))).pipe(
            Effect.map(({ bytes }) => bytes),
          ),
        onboardingCompleted: () => answer(library.hasCompletedOnboarding()),
        completeOnboarding: () => answer(library.completeOnboarding()),
        webAccess: () => answer(Effect.promise(webHost.status)),
        setWebAccess: ({ enabled }) => answer(Effect.promise(() => webHost.setEnabled(enabled))),
        resetWebAccess: () => answer(Effect.promise(webHost.reset)),
        agentAccess: () => answer(Effect.sync(agentAccess.current)),
        setAgentAccess: (next: AgentAccess) =>
          answer(Effect.tryPromise(() => agentAccess.set(next))),
        changes: () => Stream.fromPubSub(changes),
      };
    }),
  );

  const storage = libraryLayer({
    databasePath,
    appVersion,
    jobQueue: {
      requiredIdleScans: 1,
      onUpdated: (itemId) =>
        PubSub.publishUnsafe(changes, { _tag: "JobsChanged", itemIds: [itemId] }),
    },
    media: {
      // A header read on capture, kept here so a busy worker never delays a save.
      inspectImage: (bytes) => import("@inkling/jobs/thumbnail").then((m) => m.inspectImage(bytes)),
      fingerprintImage: (bytes) =>
        import("@inkling/jobs/thumbnail").then((m) => m.imageFingerprint(bytes)),
      createSnapshot: snapshotDatabase,
    },
  });

  // The lanes depend on the worker client, so closing the server stops them, and
  // hands their jobs back, before the client and the database close.
  const searchIndex = Layer.effectDiscard(
    Effect.gen(function* () {
      const library = yield* Library;
      const started = performance.now();
      yield* Effect.forkScoped(
        library.buildSearchIndex().pipe(
          Effect.tap((built) => {
            if (!built) return Effect.void;
            log("info", "search index built", { took: Math.round(performance.now() - started) });
            return publish({ _tag: "SearchIndexReady" });
          }),
          Effect.catchCause((cause) => Effect.logError("search index build failed", cause)),
        ),
      );
    }),
  );

  const health = Layer.effectDiscard(Effect.forkScoped(logLibraryHealth(libraryDirectory)));

  // Browsers get their own server, over the web host's sockets, for the calls they may make.
  const webServer = RpcServer.layer(WebLibraryRpcs.middleware(RequestLog)).pipe(
    Layer.provide(handlers),
    Layer.provide(layerRequestLog()),
    Layer.provide(RpcServer.layerProtocolSocketServer),
    Layer.provide(RpcSerialization.layerJson),
    Layer.provide(Layer.succeed(SocketServer)(webHost.socketServer)),
  );
  const closeWebHost = Layer.effectDiscard(
    Effect.addFinalizer(() => Effect.promise(webHost.close)),
  );

  const desktopServer = desktopProtocol
    ? RpcServer.layer(LibraryRpcs.middleware(RequestLog)).pipe(
        Layer.provide(handlers),
        Layer.provide(layerRequestLog()),
        Layer.provide(desktopProtocol),
      )
    : Layer.empty;

  // Fresh, or the two servers over ports would share one protocol, and an AI tool's connection
  // would answer to the whole of `LibraryRpcs`.
  const agentServer = agentProtocol
    ? RpcServer.layer(AgentRpcs.middleware(RequestLog)).pipe(
        Layer.provide(agentServerHandlers),
        Layer.provide(layerRequestLog()),
        Layer.provide(Layer.fresh(agentProtocol)),
      )
    : Layer.empty;

  const server = Layer.mergeAll(
    desktopServer,
    agentServer,
    webServer,
    closeWebHost,
    jobLanesLayer(itemChanged),
    searchIndex,
    health,
  ).pipe(Layer.provide(Layer.merge(storage, layerPorts(workerPorts))));

  return { webHost, server, changes };
}
