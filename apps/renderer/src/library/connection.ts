import { mapCard, mapDetail, mapJob, mapSpace, toPbSpaceColor } from "./connectionMappers.ts";
import type {
  AgentAccess,
  CapturedItem,
  CardPage,
  CardScope,
  ExportReport,
  ImportedLink,
  ImportReport,
  ItemContent,
  ItemRecord,
  Job,
  KindCount,
  LastExport,
  LastLinkImport,
  LibraryCard,
  LibraryChange,
  LibraryStatus,
  LinkImportReport,
  LinkImportUndo,
  Space,
  SpaceColor,
  SpaceKind,
  SpaceQuery,
  WebAccess,
} from "inkling-library-core";
import {
  createInklingClients,
  listCardsResponseFromJson,
  type ItemDetail as PbItemDetail,
  type Job as PbJob,
  JobStatus as PbJobStatus,
  type LibraryCard as PbCard,
  type Space as PbSpace,
  SpaceColor as PbSpaceColor,
  SpaceKind as PbSpaceKind,
} from "inkling-rpc";

export interface LibraryClient {
  status(input?: Record<string, never>): Promise<LibraryStatus>;
  kindCounts(input?: Record<string, never>): Promise<readonly KindCount[]>;
  cards(input: { scope: CardScope; cursor: string | null; limit: number }): Promise<CardPage>;
  cardsById(input: { ids: readonly string[] }): Promise<readonly LibraryCard[]>;
  item(input: { id: string }): Promise<ItemRecord | null>;
  itemContent(input: { id: string }): Promise<ItemContent>;
  articleHtml(input: { id: string }): Promise<string | null>;
  search(input: {
    query: string;
    limit: number;
    semantic?: boolean;
    instant?: boolean;
  }): Promise<readonly LibraryCard[]>;
  similar(input: {
    id: string;
    by: "text" | "image";
    limit: number;
  }): Promise<readonly LibraryCard[]>;
  shuffle(input: { spaceId?: string; limit: number }): Promise<readonly LibraryCard[]>;
  createNote(input: {
    title?: string;
    body: string;
    metadata?: Record<string, unknown>;
    sample?: boolean;
  }): Promise<CapturedItem>;
  createQuote(input: {
    body: string;
    attribution?: string;
    sourceUrl?: string;
    metadata?: Record<string, unknown>;
    sample?: boolean;
  }): Promise<CapturedItem>;
  captureUrl(input: {
    sourceUrl: string;
    captureSource?: string;
    title?: string;
  }): Promise<CapturedItem>;
  saveFile(input: {
    fileName: string;
    mimeType?: string | null;
    kind?: string | null;
    bytes: Uint8Array;
    sample?: boolean;
  }): Promise<CapturedItem>;
  saveScreenshot(input: {
    fileName: string;
    mimeType?: string | null;
    kind?: string | null;
    bytes: Uint8Array;
    sample?: boolean;
  }): Promise<boolean>;
  updateItem(input: {
    id: string;
    title?: string;
    description?: string;
    body?: string;
    bodyFormat?: string;
    note?: string;
    sourceUrl?: string;
    sourceLabel?: string;
    localAssetPath?: string;
    thumbnailPath?: string;
    metadata?: Record<string, unknown>;
    metadataPatch?: Record<string, unknown>;
  }): Promise<LibraryCard>;
  setArchived(input: { id: string; archived: boolean }): Promise<LibraryCard>;
  setArchivedMany(input: {
    ids: readonly string[];
    archived: boolean;
  }): Promise<readonly LibraryCard[]>;
  deleteItem(input: { id: string }): Promise<void>;
  deleteArchived(input?: Record<string, never>): Promise<readonly string[]>;
  sampleCount(input?: Record<string, never>): Promise<number>;
  removeSamples(input?: Record<string, never>): Promise<readonly string[]>;
  spaces(input?: Record<string, never>): Promise<readonly Space[]>;
  createSpace(input: {
    name: string;
    color?: SpaceColor;
    query?: SpaceQuery;
    kind?: SpaceKind;
  }): Promise<Space>;
  updateSpace(input: {
    id: string;
    name?: string;
    color?: SpaceColor;
    query?: SpaceQuery;
    position?: number;
  }): Promise<Space>;
  deleteSpace(input: { id: string }): Promise<void>;
  restoreSpace(input: { id: string }): Promise<readonly Space[]>;
  swapSpaces(input: { firstId: string; secondId: string }): Promise<readonly Space[]>;
  addToSpace(input: { spaceId: string; itemId: string }): Promise<void>;
  removeFromSpace(input: { spaceId: string; itemId: string }): Promise<void>;
  addManyToSpace(input: { spaceId: string; itemIds: readonly string[] }): Promise<readonly string[]>;
  removeManyFromSpace(input: {
    spaceId: string;
    itemIds: readonly string[];
  }): Promise<readonly string[]>;
  itemSpaces(input: { itemId: string }): Promise<readonly string[]>;
  itemSpaceExclusions(input: { itemId: string }): Promise<readonly string[]>;
  jobsFor(input: { itemIds: readonly string[] }): Promise<readonly Job[]>;
  activeJobs(input?: Record<string, never>): Promise<number>;
  waitForIdleJobs(input?: Record<string, never>): Promise<void>;
  retryJob(input: { jobId: string }): Promise<boolean>;
  runOcr(input: { itemId: string }): Promise<string>;
  exportLibrary(input: {
    destination: string;
    timezoneOffsetMinutes: number;
  }): Promise<ExportReport>;
  importLibrary(input: { exportDirectory: string }): Promise<ImportReport>;
  importLinks(input: {
    from: string;
    links: readonly ImportedLink[];
    dryRun?: boolean;
  }): Promise<LinkImportReport>;
  undoLinkImport(input: { batch: string }): Promise<LinkImportUndo>;
  lastLinkImport(input?: Record<string, never>): Promise<LastLinkImport | null>;
  lastExport(input?: Record<string, never>): Promise<LastExport | null>;
  librarySize(input: { refresh: boolean }): Promise<number>;
  onboardingCompleted(input?: Record<string, never>): Promise<boolean>;
  completeOnboarding(input?: Record<string, never>): Promise<void>;
  webAccess(input?: Record<string, never>): Promise<WebAccess>;
  setWebAccess(input: { enabled: boolean }): Promise<WebAccess>;
  resetWebAccess(input?: Record<string, never>): Promise<WebAccess>;
  agentAccess(input?: Record<string, never>): Promise<AgentAccess>;
  setAgentAccess(input: AgentAccess): Promise<AgentAccess>;
  changes(listener: (change: LibraryChange) => void): () => void;
}

type Listener = (client: LibraryClient) => void;
const reconnectListeners = new Set<Listener>();


/** Clamps pagination/search limits so negative, zero, or non-finite values never reach protobuf uint32 fields. */
export function clampQueryLimit(limit: number): number {
  if (!Number.isFinite(limit) || limit <= 0) return 0;
  return Math.floor(limit);
}

/** The page size the desktop app's first_cards.js asks for, the same as the library view's. */
const earlyFirstPageLimit = 100;

/**
 * The first page of the library that the desktop app asked its backend for before
 * the page loaded (crates/inkling-desktop/src/first_cards.js). Taken once; any later
 * or different page asks itself.
 */
function takeEarlyFirstPage(): Promise<unknown> | undefined {
  const holder = globalThis as { __INKLING_FIRST_CARDS__?: Promise<unknown> };
  const early = holder.__INKLING_FIRST_CARDS__;
  holder.__INKLING_FIRST_CARDS__ = undefined;
  return early;
}

export function createConnectLibraryClient(
  baseUrl: string,
  token?: string,
  desktopClient = true,
  options?: { fetch?: typeof globalThis.fetch; useBinaryFormat?: boolean },
): LibraryClient {
  const { library } = createInklingClients({
    baseUrl,
    token,
    desktopClient,
    fetch: options?.fetch,
    useBinaryFormat: options?.useBinaryFormat,
  });

  const mustCard = (c: PbCard | undefined): LibraryCard => {
    if (!c) throw new Error("Server returned empty card");
    return mapCard(c);
  };
  const mustCaptured = (item: PbItemDetail | undefined, existing: boolean): CapturedItem => {
    if (!item) throw new Error("Server returned empty captured item");
    return { ...mapDetail(item), existing };
  };

  return {
    async status() {
      const res = await library.getStatus({});
      return {
        databasePath: res.databasePath,
        fts5Enabled: res.fts5Enabled,
        schemaVersion: res.schemaVersion,
        searchIndexing: res.searchIndexing,
        itemCount: Number(res.itemCount),
      };
    },
    async kindCounts() {
      const res = await library.getKindCounts({});
      return res.counts.map((c) => ({ kind: c.kind as unknown as KindCount["kind"], count: Number(c.count) }));
    },
    async cards({ scope, cursor, limit }) {
      const safeLimit = clampQueryLimit(limit);
      if (safeLimit === 0) return { cards: [], next: null, total: 0 };
      if (scope._tag === "Active" && !cursor && safeLimit === earlyFirstPageLimit) {
        const early = await takeEarlyFirstPage();
        if (early) {
          try {
            const res = listCardsResponseFromJson(early);
            return {
              cards: res.cards.map(mapCard),
              next: res.next ?? null,
              total: Number(res.total),
            };
          } catch {
            // Falls through to asking again.
          }
        }
      }
      const pbScope =
        scope._tag === "Active"
          ? { scope: { case: "active" as const, value: true } }
          : scope._tag === "Archived"
            ? { scope: { case: "archived" as const, value: true } }
            : { scope: { case: "spaceId" as const, value: scope.spaceId } };
      const res = await library.listCards({
        scope: pbScope,
        cursor: cursor ?? undefined,
        limit: safeLimit,
      });
      return { cards: res.cards.map(mapCard), next: res.next ?? null, total: Number(res.total) };
    },
    async cardsById({ ids }) {
      const res = await library.getCardsById({ ids: [...ids] });
      return res.cards.map(mapCard);
    },
    async item({ id }) {
      const res = await library.getItem({ id });
      return res.item ? mapDetail(res.item, Boolean(res.item.hasArticleContent)) : null;
    },
    async itemContent({ id }) {
      const res = await library.getItemContent({ id });
      return { id, body: res.body, bodyFormat: res.bodyFormat };
    },
    async articleHtml({ id }) {
      const res = await library.getArticleHtml({ id });
      return res.html ?? null;
    },
    async search({ query, limit, semantic, instant }) {
      const safeLimit = clampQueryLimit(limit);
      if (safeLimit === 0) return [];
      const preservedQuery = typeof query === "string" ? query : "";
      const res = await library.searchItems({
        query: preservedQuery,
        limit: safeLimit,
        semantic: semantic ?? true,
        instant: instant ?? false,
      });
      return res.cards.map(mapCard);
    },
    async similar({ id, by, limit }) {
      const safeLimit = clampQueryLimit(limit);
      if (safeLimit === 0) return [];
      const res = await library.findSimilar({ id, by: by === "image" ? 2 : 1, limit: safeLimit });
      return res.cards.map(mapCard);
    },
    async shuffle({ spaceId, limit }) {
      const safeLimit = clampQueryLimit(limit);
      if (safeLimit === 0) return [];
      const res = await library.shuffleCards({ spaceId, limit: safeLimit });
      return res.cards.map(mapCard);
    },
    async createNote(input) {
      const res = await library.createNote({
        title: input.title,
        body: input.body,
        metadataJson: input.metadata ? JSON.stringify(input.metadata) : undefined,
        sample: input.sample ?? false,
      });
      return mustCaptured(res.item, false);
    },
    async createQuote(input) {
      const res = await library.createQuote({
        body: input.body,
        attribution: input.attribution,
        sourceUrl: input.sourceUrl,
        metadataJson: input.metadata ? JSON.stringify(input.metadata) : undefined,
        sample: input.sample ?? false,
      });
      return mustCaptured(res.item, false);
    },
    async captureUrl(input) {
      const res = await library.captureUrl({
        sourceUrl: input.sourceUrl,
        captureSource: input.captureSource,
        title: input.title,
      });
      return mustCaptured(res.item, false);
    },
    async saveFile(input) {
      const res = await library.saveFile({
        fileName: input.fileName,
        mimeType: input.mimeType ?? undefined,
        kind: input.kind ?? undefined,
        bytes: input.bytes,
        sample: input.sample ?? false,
      });
      return mustCaptured(res.item, false);
    },
    async saveScreenshot(input) {
      const res = await library.saveScreenshot({
        fileName: input.fileName,
        mimeType: input.mimeType ?? undefined,
        data: input.bytes,
      });
      return res.saved;
    },
    async updateItem(input) {
      const res = await library.updateItem({
        id: input.id,
        title: input.title,
        description: input.description,
        body: input.body,
        bodyFormat: input.bodyFormat,
        note: input.note,
        sourceUrl: input.sourceUrl,
        sourceLabel: input.sourceLabel,
        localAssetPath: input.localAssetPath,
        thumbnailPath: input.thumbnailPath,
        metadataJson: input.metadata ? JSON.stringify(input.metadata) : undefined,
        metadataPatchJson: input.metadataPatch ? JSON.stringify(input.metadataPatch) : undefined,
      });
      return mustCard(res.card);
    },
    async setArchived(input) {
      const res = await library.setArchived(input);
      return mustCard(res.card);
    },
    async setArchivedMany({ ids, archived }) {
      const res = await library.setArchivedMany({ ids: [...ids], archived });
      return res.cards.map(mapCard);
    },
    async deleteItem({ id }) {
      await library.deleteItem({ id });
    },
    async deleteArchived() {
      const res = await library.deleteArchived({});
      return res.ids;
    },
    async sampleCount() {
      const res = await library.getSampleCount({});
      return Number(res.count);
    },
    async removeSamples() {
      const res = await library.removeSamples({});
      return res.deletedIds;
    },
    async spaces() {
      const res = await library.listSpaces({});
      return res.spaces.map(mapSpace);
    },
    async createSpace(input) {
      const res = await library.createSpace({
        name: input.name,
        color: toPbSpaceColor(input.color),
        query: input.query ? { text: input.query.text ?? undefined, kind: input.query.kind ?? undefined } : undefined,
        kind: input.kind === "smart" ? PbSpaceKind.SMART : PbSpaceKind.REGULAR,
      });
      if (!res.space) throw new Error("Server returned empty space");
      return mapSpace(res.space);
    },
    async updateSpace(input) {
      const res = await library.updateSpace({
        id: input.id,
        name: input.name,
        color: toPbSpaceColor(input.color),
        query: input.query ? { text: input.query.text ?? undefined, kind: input.query.kind ?? undefined } : undefined,
        position: input.position === undefined ? undefined : BigInt(input.position),
      });
      if (!res.space) throw new Error("Server returned empty space");
      return mapSpace(res.space);
    },
    async deleteSpace({ id }) {
      await library.deleteSpace({ id });
    },
    async restoreSpace({ id }) {
      const res = await library.restoreSpace({ id });
      return res.spaces.map(mapSpace);
    },
    async swapSpaces(input) {
      const res = await library.swapSpaces(input);
      return res.spaces.map(mapSpace);
    },
    async addToSpace({ spaceId, itemId }) {
      await library.addItemsToSpace({ spaceId, itemIds: [itemId] });
    },
    async removeFromSpace({ spaceId, itemId }) {
      await library.removeItemsFromSpace({ spaceId, itemIds: [itemId] });
    },
    async addManyToSpace({ spaceId, itemIds }) {
      const res = await library.addItemsToSpace({ spaceId, itemIds: [...itemIds] });
      return res.changedItemIds;
    },
    async removeManyFromSpace({ spaceId, itemIds }) {
      const res = await library.removeItemsFromSpace({ spaceId, itemIds: [...itemIds] });
      return res.changedItemIds;
    },
    async itemSpaces({ itemId }) {
      const res = await library.listItemSpaces({ itemId });
      return res.spaceIds;
    },
    async itemSpaceExclusions({ itemId }) {
      const res = await library.listItemSpaceExclusions({ itemId });
      return res.spaceIds;
    },
    async jobsFor({ itemIds }) {
      const res = await library.listJobs({ itemIds: [...itemIds] });
      return res.jobs.map(mapJob);
    },
    async activeJobs() {
      const res = await library.getActiveJobs({});
      return Number(res.count);
    },
    async waitForIdleJobs() {
      await library.waitForIdleJobs({});
    },
    async retryJob({ jobId }) {
      const res = await library.retryJob({ jobId });
      return res.retried;
    },
    async runOcr({ itemId }) {
      const res = await library.runOcr({ itemId });
      return res.text;
    },
    async exportLibrary(input) {
      const res = await library.exportLibrary(input);
      return {
        directory: res.directory,
        items: Number(res.items),
        archivedItems: 0,
        spaces: Number(res.spaces),
        assetFiles: 0,
        skippedAssets: 0,
        databaseBytes: 0,
        assetsBytes: 0,
      };
    },
    async importLibrary(input) {
      const res = await library.importLibrary(input);
      return {
        importedItems: Number(res.imported),
        skippedDuplicateItems: Number(res.skipped),
        importedSpaces: Number(res.spaces),
        skippedDuplicateSpaces: 0,
        assetFiles: 0,
        unverifiedAssetFiles: 0,
      };
    },
    async importLinks(input) {
      const res = await library.importLinks({
        from: input.from,
        dryRun: input.dryRun ?? false,
        links: input.links.map((l) => ({
          url: l.url,
          title: l.title,
          savedAt: l.savedAt === undefined ? undefined : BigInt(l.savedAt),
          tags: l.tags ? [...l.tags] : [],
          folder: l.folder ? [...l.folder] : [],
          note: l.note,
        })),
      });
      return {
        batch: res.batch || null,
        added: Number(res.imported),
        existing: Number(res.skipped),
        rejected: Number(res.invalid),
      };
    },
    async undoLinkImport({ batch }) {
      const res = await library.undoLinkImport({ batch });
      return { removed: Array.from({ length: Number(res.deleted) }, (_, i) => `${batch}-${i}`), kept: Number(res.kept) };
    },
    async lastLinkImport() {
      const res = await library.getLastLinkImport({});
      if (!res.batch || !res.from) return null;
      return {
        batch: res.batch,
        from: res.from,
        importedAt: Number(res.importedAt ?? 0n),
        count: Number(res.count ?? 0n),
        kept: 0,
      };
    },
    async lastExport() {
      const res = await library.getLastExport({});
      if (res.exportedAt === undefined) return null;
      return { exportedAt: Number(res.exportedAt), items: Number(res.items ?? 0n) };
    },
    async librarySize(input) {
      const res = await library.getLibrarySize(input);
      return Number(res.bytes);
    },
    async onboardingCompleted() {
      const res = await library.getOnboardingCompleted({});
      return res.completed;
    },
    async completeOnboarding() {
      await library.completeOnboarding({});
    },
    async webAccess() {
      const res = await library.getWebAccess({});
      return {
        enabled: res.state?.enabled ?? false,
        url: res.state?.url ?? null,
        error: res.state?.error ?? null,
      };
    },
    async setWebAccess({ enabled }) {
      const res = await library.setWebAccess({ enabled });
      return {
        enabled: res.state?.enabled ?? false,
        url: res.state?.url ?? null,
        error: res.state?.error ?? null,
      };
    },
    async resetWebAccess() {
      const res = await library.resetWebAccess({});
      return {
        enabled: res.state?.enabled ?? false,
        url: res.state?.url ?? null,
        error: res.state?.error ?? null,
      };
    },
    async agentAccess() {
      const res = await library.getAgentAccess({});
      return { read: res.access?.read ?? false, save: res.access?.save ?? false };
    },
    async setAgentAccess(input) {
      const res = await library.setAgentAccess(input);
      return { read: res.access?.read ?? false, save: res.access?.save ?? false };
    },
    changes(listener) {
      const controller = new AbortController();
      let disposed = false;
      void (async () => {
        try {
          for await (const ev of library.watchChanges({}, { signal: controller.signal })) {
            if (disposed || controller.signal.aborted) break;
            switch (ev.change.case) {
              case "itemsChanged":
                listener({ _tag: "ItemsChanged", ids: ev.change.value.ids });
                break;
              case "itemsRemoved":
                listener({ _tag: "ItemsRemoved", ids: ev.change.value.ids });
                break;
              case "spacesChanged":
                listener({ _tag: "SpacesChanged" });
                break;
              case "jobsChanged":
                listener({ _tag: "JobsChanged", itemIds: ev.change.value.ids });
                break;
              case "libraryReplaced":
                listener({ _tag: "LibraryReplaced" });
                break;
              case "searchIndexReady":
                listener({ _tag: "SearchIndexReady" });
                break;
            }
          }
        } catch {
          // Stream closed on unmount or backend restart.
        }
      })();
      return () => {
        if (disposed) return;
        disposed = true;
        if (!controller.signal.aborted) {
          controller.abort();
        }
      };
    },
  };
}

let cachedClient: Promise<LibraryClient> | undefined;

interface TauriBootstrapGlobal {
  rpcBaseUrl?: string;
  pairingToken?: string;
}

/** Resolves the Connect-RPC client (Tauri v2 in-process Rust backend or web preview). */
export function libraryClient(): Promise<LibraryClient> {
  if (cachedClient) return cachedClient;

  const win = typeof window !== "undefined" ? (window as Window & { __INKLING_BOOTSTRAP__?: TauriBootstrapGlobal }) : undefined;
  const bootstrap = win?.__INKLING_BOOTSTRAP__;
  if (bootstrap?.rpcBaseUrl) {
    const client = createConnectLibraryClient(bootstrap.rpcBaseUrl, bootstrap.pairingToken, true);
    cachedClient = Promise.resolve(client);
    return cachedClient;
  }

  if (import.meta.env.DEV || import.meta.env.MODE === "preview" || import.meta.env.MODE === "site") {
    cachedClient = import("./preview/client.ts").then(({ createPreviewClient }) =>
      createPreviewClient(),
    );
    return cachedClient;
  }

  const origin = typeof location !== "undefined" ? location.origin : "http://127.0.0.1:41930";
  cachedClient = Promise.resolve(createConnectLibraryClient(origin, undefined, false));
  return cachedClient;
}

export function onReconnect(listener: Listener): () => void {
  reconnectListeners.add(listener);
  return () => reconnectListeners.delete(listener);
}
