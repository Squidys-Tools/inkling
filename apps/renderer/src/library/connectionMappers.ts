import type { ItemKind } from "inkling-library-core/item-kinds";
import type {
  ItemRecord,
  Job,
  LibraryCard,
  Space,
  SpaceColor,
} from "inkling-library-core/models";
import {
  JobStatus as PbJobStatus,
  SpaceColor as PbSpaceColor,
  SpaceKind as PbSpaceKind,
  type ItemDetail as PbItemDetail,
  type Job as PbJob,
  type LibraryCard as PbCard,
  type Space as PbSpace,
} from "inkling-rpc";

export function parseJsonObject(raw: string | undefined): Record<string, unknown> {
  const trimmed = raw?.trim();
  if (!trimmed) return {};
  try {
    const parsed: unknown = JSON.parse(trimmed);
    return typeof parsed === "object" && parsed !== null && !Array.isArray(parsed)
      ? (parsed as Record<string, unknown>)
      : {};
  } catch {
    return {};
  }
}

export function mapCard(card: PbCard): LibraryCard {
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
    metadata: parseJsonObject(card.metadataJson),
    hasArticleContent: card.hasArticleContent,
    updatedAt: Number(card.updatedAt),
  };
}

export function mapDetail(item: PbItemDetail, hasArticleContent = false): ItemRecord {
  return {
    id: item.id,
    kind: item.kind,
    title: item.title ?? null,
    description: item.description ?? null,
    sourceUrl: item.sourceUrl ?? null,
    sourceLabel: item.sourceLabel ?? null,
    localAssetPath: item.localAssetPath ?? null,
    thumbnailPath: item.thumbnailPath ?? null,
    palette: item.palette,
    ocrText: item.ocrText,
    createdAt: Number(item.createdAt),
    archived: item.archived,
    body: item.body,
    bodyFormat: item.bodyFormat,
    note: item.note,
    metadata: parseJsonObject(item.metadataJson),
    updatedAt: Number(item.updatedAt),
    hasArticleContent,
  };
}

export function mapSpaceColor(color: PbSpaceColor): SpaceColor {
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

export function toPbSpaceColor(color?: SpaceColor): PbSpaceColor | undefined {
  if (!color) return undefined;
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

export function mapSpace(s: PbSpace): Space {
  return {
    id: s.id,
    name: s.name,
    color: mapSpaceColor(s.color),
    query: { text: s.query?.text ?? null, kind: s.query?.kind ?? null },
    kind: s.kind === PbSpaceKind.SMART ? "smart" : "regular",
    position: Number(s.position),
    createdAt: Number(s.createdAt),
    updatedAt: Number(s.updatedAt),
    itemCount: s.itemCount === undefined ? undefined : Number(s.itemCount),
  };
}

export function mapJob(j: PbJob): Job {
  const status =
    j.status === PbJobStatus.PROCESSING
      ? "processing"
      : j.status === PbJobStatus.COMPLETED
        ? "completed"
        : j.status === PbJobStatus.FAILED
          ? "failed"
          : "pending";
  return {
    id: j.id,
    itemId: j.itemId,
    kind: j.kind,
    status,
    retryCount: j.retryCount,
    maxRetries: j.maxRetries,
    errorMessage: j.errorMessage ?? null,
    createdAt: Number(j.createdAt),
    startedAt: j.startedAt === undefined ? null : Number(j.startedAt),
    completedAt: j.completedAt === undefined ? null : Number(j.completedAt),
    progressCurrent: Number(j.progressCurrent),
    progressTotal: j.progressTotal === undefined ? null : Number(j.progressTotal),
    progressMessage: j.progressMessage ?? null,
  };
}

/** Creates a 100%-native Connect-RPC LibraryClient talking directly to the Rust backend. */
