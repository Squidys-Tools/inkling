import type { MessagePortMain } from "electron";
import {
  type ItemDetail,
  type ItemRecord,
  type LibraryCannotOpen,
  LibraryError,
  LibraryRpcs,
  type CapturedItem,
  type LibraryChange,
  WebLibraryRpcs,
} from "@inkling/contracts";
import { colorQuery } from "@inkling/ingestion/colors";
import { smartSpaceSubjects } from "@inkling/ingestion/photo-subjects";
import { layerProtocol, type PortSource, queuedPorts } from "@inkling/rpc-electron/server";
import { Cause, Effect, Exit, Fiber, Layer, PubSub, Stream } from "effect";
import { RpcSerialization, RpcServer } from "effect/rpc";
import { SocketServer } from "effect/socket/SocketServer";
import { join } from "node:path";
import { prefetchQueryVector, queryVector, warmQueryModel } from "./jobs/query-vector.ts";
import { jobLanesLayer } from "./jobs/runtime.ts";
import { makeSubjectVectors } from "./jobs/subject-vectors.ts";
import { layerPorts } from "./jobs/worker-client.ts";
import { createLibrarySizeCache } from "./library-size.ts";
import { errorMessage } from "./storage/errors.ts";
import { JobQueue } from "./storage/jobs.ts";
import { Library, libraryLayer } from "./storage/library.ts";
import { cardItem } from "./storage/rows.ts";
import { photoSearchSubjects, supplementPhotoMatches } from "./storage/photo-search.ts";
import { snapshotDatabase } from "./storage/sqlite-snapshot.ts";
import { createWebHost } from "./web-host.ts";

// The library process: the only owner of the SQLite file. Main starts it with
// the library directory and app version and hands it one port per client.
const directoryFlag = process.argv.indexOf("--library-directory");
const libraryDirectory = process.argv[directoryFlag + 1];
if (directoryFlag < 0 || !libraryDirectory) throw new Error("--library-directory is required");
const versionFlag = process.argv.indexOf("--app-version");
const appVersion = process.argv[versionFlag + 1];
if (versionFlag < 0 || !appVersion) throw new Error("--app-version is required");
const rendererFlag = process.argv.indexOf("--renderer-directory");
const rendererDirectory = process.argv[rendererFlag + 1];
if (rendererFlag < 0 || !rendererDirectory) throw new Error("--renderer-directory is required");

// Main sends the worker's port and each client's as soon as both processes run,
// before the server listens, and parentPort drops a message nobody hears: both wait here.
let waitingWorkerPort: MessagePortMain | undefined;
let onWorkerPort: ((port: MessagePortMain) => void) | undefined;
const clients = queuedPorts();
process.parentPort.on("message", ({ data, ports }) => {
  const type = (data as { type?: unknown } | null)?.type;
  if (type === "connect") for (const port of ports) clients.offer(port);
  if (type !== "worker") return;
  for (const port of ports) {
    if (onWorkerPort) onWorkerPort(port);
    else {
      waitingWorkerPort?.close();
      waitingWorkerPort = port;
    }
  }
});
const workerPorts: PortSource = (onPort) => {
  onWorkerPort = onPort;
  if (waitingWorkerPort) onPort(waitingWorkerPort);
  waitingWorkerPort = undefined;
  return () => {
    onWorkerPort = undefined;
  };
};

const databasePath = join(libraryDirectory, "library.sqlite3");
// Kept beside the database, not in it, so an export never carries the pairing secret.
const webHost = await createWebHost({
  settingsPath: join(libraryDirectory, "web-access.json"),
  rendererDirectory,
  assetsDirectory: join(libraryDirectory, "assets"),
});
const librarySize = createLibrarySizeCache(databasePath, join(libraryDirectory, "assets"));
const changes = Effect.runSync(PubSub.unbounded<LibraryChange>());
const publish = (change: LibraryChange) => PubSub.publish(changes, change);

const { loadSubjectVectors, loadPhotoSearchVectors } = makeSubjectVectors();

// Every failure reaches the renderer as one message it can show.
const failure = (cause: unknown) => new LibraryError({ message: errorMessage(cause) });
const answer = <A, E, R>(effect: Effect.Effect<A, E, R>) => Effect.mapError(effect, failure);
const itemChanged = (id: string) => publish({ _tag: "ItemsChanged", ids: [id] });

// Small writes answer with the card, and the item view gets everything but the
// article HTML, which only the reader asks for: full content stays off IPC.
const articleHtml = (item: ItemDetail | null) =>
  typeof item?.metadata.html === "string" && item.metadata.html.trim() ? item.metadata.html : null;
const itemRecord = (item: ItemDetail | null): ItemRecord | null =>
  item && {
    ...item,
    metadata: Object.fromEntries(Object.entries(item.metadata).filter(([key]) => key !== "html")),
    hasArticleContent: articleHtml(item) !== null,
  };

const handlers = LibraryRpcs.toLayer(
  Effect.gen(function* () {
    const library = yield* Library;
    const jobs = yield* JobQueue;
    // The first search should not pay for loading the query model.
    yield* Effect.forkDetach(warmQueryModel);
    // Announce every write, so each window refetches that one card.
    const written = <A extends { id: string }, E, R>(effect: Effect.Effect<A, E, R>) =>
      answer(effect).pipe(Effect.tap((item) => itemChanged(item.id)));
    // A repeat that restored an archived item changes the counts, like setArchived.
    const announceCapture = (item: { id: string; existing: boolean; restored: boolean }) =>
      item.restored
        ? Effect.andThen(itemChanged(item.id), publish({ _tag: "SpacesChanged" }))
        : item.existing
          ? Effect.void
          : itemChanged(item.id);
    const captured = <E, R>(effect: Effect.Effect<CapturedItem & { restored: boolean }, E, R>) =>
      answer(effect).pipe(Effect.tap(announceCapture));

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
                  return yield* library.spaceCardsPage(scope.spaceId, cursor, limit, null, prompts);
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
      search: ({ query, limit, semantic }) => {
        const visual = photoSearchSubjects(query).length > 0;
        // "red car" searches its text for "car" and ranks red cars first; the embeddings
        // and photo prompts still read the whole query.
        const { families, rest } = colorQuery(query);
        const words = rest || query;
        const ranked = queryVector(query).pipe(
          Effect.flatMap((vector) => library.searchItems(words, limit, vector)),
        );
        const results =
          semantic === false
            ? Effect.forkDetach(
                Effect.all(
                  [
                    prefetchQueryVector(query),
                    visual ? loadPhotoSearchVectors(query) : Effect.void,
                  ],
                  { concurrency: 2 },
                ),
              ).pipe(Effect.andThen(library.searchItems(words, limit, null)))
            : !visual
              ? ranked
              : Effect.all(
                  {
                    ranked,
                    photos: loadPhotoSearchVectors(query).pipe(
                      Effect.flatMap((prompts) =>
                        library.searchPhotoSubjects(query, limit, prompts),
                      ),
                    ),
                  },
                  { concurrency: 2 },
                ).pipe(
                  Effect.map(({ ranked, photos }) => supplementPhotoMatches(ranked, photos, limit)),
                );
        return answer(
          families.length
            ? results.pipe(
                Effect.flatMap((cards) =>
                  library.searchByColor(cards, families, { limit, onlyColors: !rest }),
                ),
              )
            : results,
        );
      },
      similar: ({ id, by, limit }) => answer(library.searchSimilar(id, by, limit)),
      createNote: (input) => written(library.createNote(input)),
      createQuote: (input) => written(library.createQuote(input)),
      captureUrl: (input) => captured(library.captureUrl(input)),
      saveFile: (input) => captured(library.saveFile(input)),
      saveScreenshot: (input) =>
        answer(library.saveScreenshotItem(input)).pipe(
          Effect.tap(announceCapture),
          Effect.map((saved) => !saved.existing),
        ),
      updateItem: (input) => written(Effect.map(library.updateItem(input), cardItem)),
      // Archiving or deleting an item changes the counts of the Spaces it is in.
      setArchived: ({ id, archived }) =>
        written(Effect.map(library.archiveItem(id, archived), cardItem)).pipe(
          Effect.tap(() => publish({ _tag: "SpacesChanged" })),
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
        answer(library.deleteSpace(id)).pipe(Effect.tap(() => publish({ _tag: "SpacesChanged" }))),
      restoreSpace: ({ id }) =>
        answer(library.restoreSpace(id)).pipe(Effect.tap(() => publish({ _tag: "SpacesChanged" }))),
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
      itemSpaces: ({ itemId }) => answer(library.listItemSpaces(itemId)),
      itemSpaceExclusions: ({ itemId }) => answer(library.listSpaceExclusions(itemId)),
      jobsFor: ({ itemIds }) => answer(jobs.getForItems(itemIds)),
      activeJobs: () => answer(jobs.countActive()),
      retryJob: ({ jobId }) => answer(jobs.retry(jobId)),
      runOcr: ({ itemId }) => answer(jobs.enqueueOcr(itemId)),
      exportLibrary: ({ destination, timezoneOffsetMinutes }) =>
        answer(library.exportLibrary(destination, timezoneOffsetMinutes)),
      importLibrary: ({ exportDirectory }) =>
        answer(library.importLibrary(exportDirectory)).pipe(
          Effect.tap(() => publish({ _tag: "LibraryReplaced" })),
        ),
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
      changes: () => Stream.fromPubSub(changes),
    };
  }),
);

const storage = libraryLayer({
  databasePath,
  appVersion,
  jobQueue: {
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
    yield* Effect.forkScoped(
      library.buildSearchIndex().pipe(
        Effect.tap((built) => (built ? publish({ _tag: "SearchIndexReady" }) : Effect.void)),
        Effect.catchCause((cause) => Effect.logError("search index build failed", cause)),
      ),
    );
  }),
);

// Browsers get their own server, over the web host's sockets, for the calls they may make.
const webServer = RpcServer.layer(WebLibraryRpcs).pipe(
  Layer.provide(handlers),
  Layer.provide(RpcServer.layerProtocolSocketServer),
  Layer.provide(RpcSerialization.layerJson),
  Layer.provide(Layer.succeed(SocketServer)(webHost.socketServer)),
);
const closeWebHost = Layer.effectDiscard(Effect.addFinalizer(() => Effect.promise(webHost.close)));

const server = Layer.mergeAll(
  RpcServer.layer(LibraryRpcs).pipe(
    Layer.provide(handlers),
    Layer.provide(layerProtocol(clients.source)),
  ),
  webServer,
  closeWebHost,
  jobLanesLayer(itemChanged),
  searchIndex,
).pipe(Layer.provide(Layer.merge(storage, layerPorts(workerPorts))));

const launched: Effect.Effect<never, unknown> = Layer.launch(server);
const fiber = Effect.runFork(launched);
let stopping = false;
// A library that fails to open, such as one from a newer schema, leaves this
// process idle rather than crashing, so main shows why instead of restarting it.
// A failed cleanup on quit is not one: the user already asked to stop.
fiber.addObserver((exit) => {
  if (stopping || Exit.isSuccess(exit)) return;
  const report: LibraryCannotOpen = {
    type: "cannot-open",
    message: errorMessage(Cause.squash(exit.cause)),
  };
  process.parentPort.postMessage(report);
});

// Main asks for a clean stop on quit: interrupting the server hands running
// jobs back and closes the database before the process exits.
process.parentPort.on("message", ({ data }) => {
  if ((data as { type?: unknown } | null)?.type !== "shutdown") return;
  stopping = true;
  Effect.runFork(Fiber.interrupt(fiber)).addObserver(() => process.exit(0));
});
