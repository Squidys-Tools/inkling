import type { ItemKind } from "./item-kinds.ts";

export interface CardMetadata {
  social?: unknown;
  imageUrls?: unknown;
  imageDimensions?: unknown;
  leadImagePath?: unknown;
  mediaWidth?: unknown;
  mediaHeight?: unknown;
  mediaAspectRatio?: unknown;
  pdfPageCount?: unknown;
  durationSeconds?: unknown;
  fileSizeBytes?: unknown;
  readingMinutes?: unknown;
  author?: unknown;
  book?: unknown;
}

export interface LibraryCard {
  id: string;
  kind: string;
  title: string | null;
  description: string | null;
  sourceUrl: string | null;
  sourceLabel: string | null;
  localAssetPath: string | null;
  thumbnailPath: string | null;
  palette?: readonly string[];
  ocrText: string;
  createdAt: number;
  archived: boolean;
  metadata: CardMetadata;
  hasArticleContent: boolean;
  updatedAt: number;
}

export interface ItemDetail {
  id: string;
  kind: string;
  title: string | null;
  description: string | null;
  sourceUrl: string | null;
  sourceLabel: string | null;
  localAssetPath: string | null;
  thumbnailPath: string | null;
  palette?: readonly string[];
  ocrText: string;
  createdAt: number;
  archived: boolean;
  body: string;
  bodyFormat: string;
  note: string;
  metadata: Record<string, unknown>;
  updatedAt: number;
}

export interface ItemRecord extends ItemDetail {
  hasArticleContent: boolean;
}

export interface CapturedItem extends ItemDetail {
  existing: boolean;
}

export interface ItemContent {
  id: string;
  body: string;
  bodyFormat: string;
}

export interface CardPage {
  cards: readonly LibraryCard[];
  next: string | null;
  total: number;
}

export type CardScope =
  | { _tag: "Active" }
  | { _tag: "Archived" }
  | { _tag: "Space"; spaceId: string };

export type XVerified = "blue" | "business" | "government";
export interface XPostEntity {
  kind: "url" | "mention" | "hashtag" | "cashtag";
  start: number;
  end: number;
  url?: string;
}
export interface XPostMedia {
  kind: "photo" | "video" | "gif";
  url: string;
  width: number;
  height: number;
  alt?: string;
  durationSeconds?: number;
  path?: string;
}
export interface XPostAuthorFields {
  authorName?: string;
  authorHandle?: string;
  verified?: XVerified;
  avatarUrl?: string;
  avatarPath?: string;
  squareAvatar?: boolean;
}
export interface XQuotedPost extends XPostAuthorFields {
  postId: string;
  postUrl: string;
  text: string;
  entities?: XPostEntity[];
  media?: XPostMedia[];
  publishedDate?: string | null;
}
export interface XPostLinkCard {
  url: string;
  domain?: string;
  title?: string;
  description?: string;
  imageUrl?: string;
  imageWidth?: number;
  imageHeight?: number;
  imagePath?: string;
  large: boolean;
}
export interface XPostPoll {
  choices: Array<{ label: string; votes?: number }>;
  endsAt?: string;
  final: boolean;
}
export interface XPost extends XPostAuthorFields {
  provider: "x";
  postUrl: string;
  postId: string;
  embedHtml?: string;
  authorUrl?: string;
  text?: string;
  publishedDate?: string | null;
  width?: number | null;
  entities?: XPostEntity[];
  media?: XPostMedia[];
  quote?: XQuotedPost;
  linkCard?: XPostLinkCard;
  poll?: XPostPoll;
  replyTo?: { postId?: string; handle?: string };
}

export type SpaceKind = "smart" | "regular";
export type SpaceColor = "blue" | "orange" | "green" | "pink" | "purple" | "yellow";

export interface SpaceQuery {
  text?: string | null;
  kind?: string | null;
}

export interface Space {
  id: string;
  name: string;
  color: SpaceColor;
  query: SpaceQuery;
  kind: SpaceKind;
  position: number;
  createdAt: number;
  updatedAt: number;
  itemCount?: number;
}

export interface Job {
  id: string;
  itemId: string;
  kind: string;
  status: "pending" | "processing" | "completed" | "failed";
  retryCount: number;
  maxRetries: number;
  errorMessage: string | null;
  createdAt: number;
  startedAt: number | null;
  completedAt: number | null;
  progressCurrent: number;
  progressTotal: number | null;
  progressMessage: string | null;
}

export interface LibraryStatus {
  databasePath: string;
  fts5Enabled: boolean;
  schemaVersion: number;
  searchIndexing: boolean;
  itemCount: number;
}

export interface KindCount {
  kind: ItemKind;
  count: number;
}

export interface ExportReport {
  directory: string;
  items: number;
  archivedItems: number;
  spaces: number;
  assetFiles: number;
  skippedAssets: number;
  databaseBytes: number;
  assetsBytes: number;
}

export interface ImportReport {
  importedItems: number;
  skippedDuplicateItems: number;
  importedSpaces: number;
  skippedDuplicateSpaces: number;
  assetFiles: number;
  unverifiedAssetFiles: number;
}

export interface ImportedLink {
  url: string;
  title?: string;
  savedAt?: number;
  tags?: readonly string[];
  folder?: readonly string[];
  note?: string;
}

export interface LinkImportReport {
  batch: string | null;
  added: number;
  existing: number;
  rejected: number;
}

export interface LinkImportUndo {
  removed: readonly string[];
  kept: number;
}

export interface LastLinkImport {
  batch: string;
  from: string;
  importedAt: number;
  count: number;
  kept: number;
}

export interface LastExport {
  exportedAt: number;
  items: number;
}

export interface WebAccess {
  enabled: boolean;
  url: string | null;
  error: string | null;
}

export interface AgentAccess {
  read: boolean;
  save: boolean;
}

export type LibraryChange =
  | { readonly _tag: "ItemsChanged"; readonly ids: readonly string[] }
  | { readonly _tag: "ItemsRemoved"; readonly ids: readonly string[] }
  | { readonly _tag: "SpacesChanged" }
  | { readonly _tag: "JobsChanged"; readonly itemIds: readonly string[] }
  | { readonly _tag: "LibraryReplaced" }
  | { readonly _tag: "SearchIndexReady" };
