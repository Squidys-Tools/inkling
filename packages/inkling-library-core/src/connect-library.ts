import {
  createInklingClients,
  type InklingClients,
  type LibraryCard as PbCard,
  type Space as PbSpace,
  SpaceColor as PbSpaceColor,
  SpaceKind as PbSpaceKind,
  type TransportOptions,
} from "inkling-rpc";
import type {
  AgentAccess,
  CardPage,
  CardScope,
  LibraryCard,
  LibraryChange,
  LibraryStatus,
  Space,
  SpaceColor,
  SpaceKind,
  WebAccess,
} from "./models.ts";

function pbColorToSpaceColor(color: PbSpaceColor): SpaceColor {
  switch (color) {
    case PbSpaceColor.ORANGE:
      return "orange";
    case PbSpaceColor.GREEN:
      return "green";
    case PbSpaceColor.PINK:
      return "pink";
    case PbSpaceColor.PURPLE:
      return "purple";
    case PbSpaceColor.YELLOW:
      return "yellow";
    default:
      return "blue";
  }
}

function spaceColorToPb(color?: SpaceColor): PbSpaceColor {
  switch (color) {
    case "orange":
      return PbSpaceColor.ORANGE;
    case "green":
      return PbSpaceColor.GREEN;
    case "pink":
      return PbSpaceColor.PINK;
    case "purple":
      return PbSpaceColor.PURPLE;
    case "yellow":
      return PbSpaceColor.YELLOW;
    default:
      return PbSpaceColor.BLUE;
  }
}

function mapCard(card: PbCard): LibraryCard {
  let metadata: Record<string, unknown> = {};
  if (card.metadataJson) {
    try {
      metadata = JSON.parse(card.metadataJson) as Record<string, unknown>;
    } catch {
      metadata = {};
    }
  }
  return {
    id: card.id,
    kind: card.kind,
    title: card.title ?? null,
    description: card.description ?? null,
    sourceUrl: card.sourceUrl ?? null,
    sourceLabel: card.sourceLabel ?? null,
    localAssetPath: card.localAssetPath ?? null,
    thumbnailPath: card.thumbnailPath ?? null,
    palette: card.palette,
    ocrText: card.ocrText,
    createdAt: Number(card.createdAt),
    archived: card.archived,
    metadata,
    hasArticleContent: card.hasArticleContent,
    updatedAt: Number(card.updatedAt),
  };
}

function mapSpace(space: PbSpace): Space {
  const kind: SpaceKind = space.kind === PbSpaceKind.SMART ? "smart" : "regular";
  return {
    id: space.id,
    name: space.name,
    color: pbColorToSpaceColor(space.color),
    query: {
      text: space.query?.text ?? null,
      kind: space.query?.kind ?? null,
    },
    kind,
    position: Number(space.position),
    createdAt: Number(space.createdAt),
    updatedAt: Number(space.updatedAt),
    itemCount: space.itemCount === undefined ? undefined : Number(space.itemCount),
  };
}

/**
 * Clean native Connect-RPC adapter backed by `dev.getinkling.v1.LibraryService`
 * and `DesktopService`, replacing legacy Effect-RPC + Electron MessagePorts.
 */
export function createConnectLibraryAdapter(options: TransportOptions) {
  const clients: InklingClients = createInklingClients(options);

  return {
    clients,

    async status(): Promise<LibraryStatus> {
      const res = await clients.library.getStatus({});
      return {
        databasePath: res.databasePath,
        fts5Enabled: res.fts5Enabled,
        schemaVersion: res.schemaVersion,
        searchIndexing: res.searchIndexing,
        itemCount: Number(res.itemCount),
      };
    },

    async cards(input: {
      scope: CardScope;
      cursor: string | null;
      limit: number;
    }): Promise<CardPage> {
      const scope =
        input.scope._tag === "Active"
          ? { scope: { case: "active" as const, value: true } }
          : input.scope._tag === "Archived"
            ? { scope: { case: "archived" as const, value: true } }
            : { scope: { case: "spaceId" as const, value: input.scope.spaceId } };
      const res = await clients.library.listCards({
        scope,
        cursor: input.cursor ?? undefined,
        limit: input.limit,
      });
      return {
        cards: res.cards.map(mapCard),
        next: res.next ?? null,
        total: Number(res.total),
      };
    },

    async search(input: {
      query: string;
      limit: number;
      semantic?: boolean;
      instant?: boolean;
    }): Promise<LibraryCard[]> {
      const res = await clients.library.searchItems({
        query: input.query,
        limit: input.limit,
        semantic: input.semantic ?? true,
        instant: input.instant ?? false,
      });
      return res.cards.map(mapCard);
    },

    async spaces(): Promise<Space[]> {
      const res = await clients.library.listSpaces({});
      return res.spaces.map(mapSpace);
    },

    async createSpace(input: {
      name: string;
      color?: SpaceColor;
      kind?: SpaceKind;
    }): Promise<Space> {
      const res = await clients.library.createSpace({
        name: input.name,
        color: spaceColorToPb(input.color),
        kind: input.kind === "smart" ? PbSpaceKind.SMART : PbSpaceKind.REGULAR,
      });
      if (!res.space) throw new Error("Server returned empty space");
      return mapSpace(res.space);
    },

    async webAccess(): Promise<WebAccess> {
      const res = await clients.library.getWebAccess({});
      return {
        enabled: res.state?.enabled ?? false,
        url: res.state?.url ?? null,
        error: res.state?.error ?? null,
      };
    },

    async agentAccess(): Promise<AgentAccess> {
      const res = await clients.library.getAgentAccess({});
      return {
        read: res.access?.read ?? false,
        save: res.access?.save ?? false,
      };
    },

    async setAgentAccess(input: AgentAccess): Promise<AgentAccess> {
      const res = await clients.library.setAgentAccess(input);
      return {
        read: res.access?.read ?? false,
        save: res.access?.save ?? false,
      };
    },

    async *watchChanges(signal?: AbortSignal): AsyncIterable<LibraryChange> {
      for await (const event of clients.library.watchChanges({}, { signal })) {
        switch (event.change.case) {
          case "itemsChanged":
            yield { _tag: "ItemsChanged", ids: event.change.value.ids };
            break;
          case "itemsRemoved":
            yield { _tag: "ItemsRemoved", ids: event.change.value.ids };
            break;
          case "spacesChanged":
            yield { _tag: "SpacesChanged" };
            break;
          case "jobsChanged":
            yield { _tag: "JobsChanged", itemIds: event.change.value.ids };
            break;
          case "libraryReplaced":
            yield { _tag: "LibraryReplaced" };
            break;
          case "searchIndexReady":
            yield { _tag: "SearchIndexReady" };
            break;
        }
      }
    },
  };
}

export type ConnectLibraryAdapter = ReturnType<typeof createConnectLibraryAdapter>;
