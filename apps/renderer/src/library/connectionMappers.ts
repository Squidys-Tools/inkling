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

const OPEN_BRACE_CODE = 123;

const PB_TO_SPACE_COLOR: Partial<Record<PbSpaceColor, SpaceColor>> = {
  [PbSpaceColor.ORANGE]: "orange",
  [PbSpaceColor.GREEN]: "green",
  [PbSpaceColor.PINK]: "pink",
  [PbSpaceColor.PURPLE]: "purple",
  [PbSpaceColor.YELLOW]: "yellow",
  [PbSpaceColor.BLUE]: "blue",
};

const SPACE_COLOR_TO_PB: Record<SpaceColor, PbSpaceColor> = {
  orange: PbSpaceColor.ORANGE,
  green: PbSpaceColor.GREEN,
  pink: PbSpaceColor.PINK,
  purple: PbSpaceColor.PURPLE,
  yellow: PbSpaceColor.YELLOW,
  blue: PbSpaceColor.BLUE,
};

const PB_TO_JOB_STATUS: Partial<Record<PbJobStatus, Job["status"]>> = {
  [PbJobStatus.PROCESSING]: "processing",
  [PbJobStatus.COMPLETED]: "completed",
  [PbJobStatus.FAILED]: "failed",
};

export function parseJsonObject(raw: string | undefined): Record<string, unknown> {
  if (!raw) return {};
  const trimmed = raw.trim();
  if (!trimmed || trimmed === "{}" || trimmed.charCodeAt(0) !== OPEN_BRACE_CODE) return {};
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
  return PB_TO_SPACE_COLOR[color] ?? "blue";
}

export function toPbSpaceColor(color?: SpaceColor): PbSpaceColor | undefined {
  if (!color) return undefined;
  return SPACE_COLOR_TO_PB[color] ?? PbSpaceColor.BLUE;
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
  return {
    id: j.id,
    itemId: j.itemId,
    kind: j.kind,
    status: PB_TO_JOB_STATUS[j.status] ?? "pending",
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
