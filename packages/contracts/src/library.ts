import { Schema } from "effect";
import { Rpc, RpcGroup } from "effect/rpc";
import { AgentAccess } from "./agent.ts";
import {
  CardPage,
  ExportReport,
  ImportReport,
  ItemContent,
  ItemDetail,
  Job,
  KindCount,
  LastExport,
  LibraryCard,
  LibraryChange,
  LibraryStatus,
  LastLinkImport,
  LinkImportReport,
  LinkImportUndo,
  Space,
  SpaceColor,
  SpaceKind,
  SpaceQuery,
} from "./models.ts";

export const UNSUPPORTED_IMAGE_ERROR = "unsupported-image";

// The renderer shows `message` verbatim, so its wording is part of the contract.
export class LibraryError extends Schema.TaggedError<LibraryError>()("LibraryError", {
  message: Schema.String,
  code: Schema.optional(Schema.Literal(UNSUPPORTED_IMAGE_ERROR)),
}) {}

const Text = Schema.String;
const OptionalText = Schema.optional(Schema.String);
const Metadata = Schema.Record(Schema.String, Schema.Unknown);
const ById = { id: Text };
const Ids = { ids: Schema.Array(Text) };
const call = <
  const Tag extends string,
  Payload extends Schema.Struct.Fields,
  Success extends Schema.Top,
>(
  tag: Tag,
  payload: Payload,
  success: Success,
) => Rpc.make(tag, { payload, success, error: LibraryError });

// Marks an item added as one of the welcome's samples, which `removeSamples` deletes.
// Only a capture that creates an item marks it; one that answers an existing item never does.
const Sample = Schema.optional(Schema.Boolean);

export const CreateNoteInput = Schema.Struct({
  title: OptionalText,
  body: Text,
  metadata: Schema.optional(Metadata),
  sample: Sample,
});
export type CreateNoteInput = typeof CreateNoteInput.Type;

export const CreateQuoteInput = Schema.Struct({
  body: Text,
  attribution: OptionalText,
  sourceUrl: OptionalText,
  metadata: Schema.optional(Metadata),
  sample: Sample,
});
export type CreateQuoteInput = typeof CreateQuoteInput.Type;

export const CaptureUrlInput = Schema.Struct({
  sourceUrl: Text,
  captureSource: OptionalText,
  title: OptionalText,
});
export type CaptureUrlInput = typeof CaptureUrlInput.Type;

/** One link read from another app's export, as `@inkling/ingestion/link-import` reads it. */
export const ImportedLink = Schema.Struct({
  url: Text,
  title: OptionalText,
  savedAt: Schema.optional(Schema.Number),
  tags: Schema.optional(Schema.Array(Text)),
  /** The folder it was filed in, outermost first. */
  folder: Schema.optional(Schema.Array(Text)),
  note: OptionalText,
});
export type ImportedLink = typeof ImportedLink.Type;

/**
 * Saves links from another app. `from` names the app in the item view ("Pocket"). Each new
 * page is a link card at once, dated when it was saved there; pages the library already
 * holds are skipped. `dryRun` counts without saving, for the summary before an import.
 */
export const ImportLinksInput = Schema.Struct({
  from: Text,
  links: Schema.Array(ImportedLink),
  dryRun: Schema.optional(Schema.Boolean),
});
export type ImportLinksInput = typeof ImportLinksInput.Type;

export const SaveFileInput = Schema.Struct({
  fileName: Text,
  mimeType: Schema.optional(Schema.NullOr(Text)),
  kind: Schema.optional(Schema.NullOr(Text)),
  bytes: Schema.Uint8Array,
  sample: Sample,
});
export type SaveFileInput = typeof SaveFileInput.Type;

export const UpdateItemInput = Schema.Struct({
  id: Text,
  title: OptionalText,
  description: OptionalText,
  body: OptionalText,
  bodyFormat: OptionalText,
  // The user's note on an item that is not a note, stored as given; "" clears it.
  note: OptionalText,
  sourceUrl: OptionalText,
  sourceLabel: OptionalText,
  localAssetPath: OptionalText,
  thumbnailPath: OptionalText,
  metadata: Schema.optional(Metadata),
  metadataPatch: Schema.optional(Metadata),
});
export type UpdateItemInput = typeof UpdateItemInput.Type;

export const CreateSpaceInput = Schema.Struct({
  name: Text,
  color: Schema.optional(SpaceColor),
  query: Schema.optional(SpaceQuery),
  kind: Schema.optional(SpaceKind),
});
export type CreateSpaceInput = typeof CreateSpaceInput.Type;

export const UpdateSpaceInput = Schema.Struct({
  id: Text,
  name: OptionalText,
  color: Schema.optional(SpaceColor),
  query: Schema.optional(SpaceQuery),
  position: Schema.optional(Schema.Number),
});
export type UpdateSpaceInput = typeof UpdateSpaceInput.Type;

// The item view's record: the detail without its article HTML, which only the reader reads.
export const ItemRecord = Schema.Struct({
  ...ItemDetail.fields,
  hasArticleContent: Schema.Boolean,
});
export type ItemRecord = typeof ItemRecord.Type;

// What a capture resolved to. `existing` is true when the library already had this capture,
// and nothing new was saved.
export const CapturedItem = Schema.Struct({ ...ItemDetail.fields, existing: Schema.Boolean });
export type CapturedItem = typeof CapturedItem.Type;

export const CardScope = Schema.Union([
  Schema.TaggedStruct("Active", {}),
  Schema.TaggedStruct("Archived", {}),
  Schema.TaggedStruct("Space", { spaceId: Text }),
]);
export type CardScope = typeof CardScope.Type;

/**
 * Whether a browser can open this library, and the link that pairs it. `url` is null
 * while off or when the host cannot start; `error` says why it cannot.
 */
export const WebAccess = Schema.Struct({
  enabled: Schema.Boolean,
  url: Schema.NullOr(Text),
  error: Schema.NullOr(Text),
});
export type WebAccess = typeof WebAccess.Type;

export const LibraryRpcs = RpcGroup.make(
  call("status", {}, LibraryStatus),
  // Unarchived items per card kind, largest first, kinds with none left out.
  call("kindCounts", {}, Schema.Array(KindCount)),
  call("cards", { scope: CardScope, cursor: Schema.NullOr(Text), limit: Schema.Number }, CardPage),
  // Archived cards too: each card says which scope it belongs to. Deleted ids are absent.
  call("cardsById", Ids, Schema.Array(LibraryCard)),
  call("item", ById, Schema.NullOr(ItemRecord)),
  call("itemContent", ById, ItemContent),
  // The reader's sanitizer is the trust boundary for this HTML; null when the item has none.
  call("articleHtml", ById, Schema.NullOr(Text)),
  // `query` is plain text with no operators; a Smart Space's `kind` is the structured filter.
  // `semantic: false` answers from text alone and starts the query's embedding for the
  // semantic pass. `instant: true`, sent per keystroke, answers from text alone, at most
  // `instantSearchLimit` cards, starts nothing, and answers no color query.
  call(
    "search",
    {
      query: Text,
      limit: Schema.Number,
      semantic: Schema.optional(Schema.Boolean),
      instant: Schema.optional(Schema.Boolean),
    },
    Schema.Array(LibraryCard),
  ),
  call(
    "similar",
    { id: Text, by: Schema.Literals(["text", "image"]), limit: Schema.Number },
    Schema.Array(LibraryCard),
  ),

  // Up to `limit` distinct unarchived items in random order, from a Space when one is named.
  call("shuffle", { spaceId: OptionalText, limit: Schema.Number }, Schema.Array(LibraryCard)),

  call("createNote", CreateNoteInput.fields, CapturedItem),
  call("createQuote", CreateQuoteInput.fields, CapturedItem),
  call("captureUrl", CaptureUrlInput.fields, CapturedItem),
  call("saveFile", SaveFileInput.fields, CapturedItem),
  call("saveScreenshot", SaveFileInput.fields, Schema.Boolean),
  call("updateItem", UpdateItemInput.fields, LibraryCard),
  call("setArchived", { id: Text, archived: Schema.Boolean }, LibraryCard),
  /**
   * Archives or restores many items at once. Unknown ids and items already in that state are
   * skipped, and the answer is the cards it moved, so an undo reverses exactly those.
   */
  call(
    "setArchivedMany",
    { ids: Schema.Array(Text), archived: Schema.Boolean },
    Schema.Array(LibraryCard),
  ),
  call("deleteItem", ById, Schema.Void),
  /** Deletes every archived item, and answers the ids it deleted. */
  call("deleteArchived", {}, Schema.Array(Text)),
  /** How many items, archived ones too, are still samples. */
  call("sampleCount", {}, Schema.Number),
  /** Deletes every item that is still a sample, and answers the ids it deleted. */
  call("removeSamples", {}, Schema.Array(Text)),

  call("spaces", {}, Schema.Array(Space)),
  call("createSpace", CreateSpaceInput.fields, Space),
  call("updateSpace", UpdateSpaceInput.fields, Space),
  call("deleteSpace", ById, Schema.Void),
  /** Undoes a recent deleteSpace in this session, with the items and removals it held. */
  call("restoreSpace", ById, Schema.Array(Space)),
  call("swapSpaces", { firstId: Text, secondId: Text }, Schema.Array(Space)),
  call("addToSpace", { spaceId: Text, itemId: Text }, Schema.Void),
  call("removeFromSpace", { spaceId: Text, itemId: Text }, Schema.Void),
  /**
   * addToSpace and removeFromSpace for many items at once. Unknown ids are skipped, and the
   * answer is the ids whose place in the Space changed, so an undo reverses exactly those.
   */
  call("addManyToSpace", { spaceId: Text, itemIds: Schema.Array(Text) }, Schema.Array(Text)),
  call("removeManyFromSpace", { spaceId: Text, itemIds: Schema.Array(Text) }, Schema.Array(Text)),
  call("itemSpaces", { itemId: Text }, Schema.Array(Text)),
  call("itemSpaceExclusions", { itemId: Text }, Schema.Array(Text)),

  call("jobsFor", { itemIds: Schema.Array(Text) }, Schema.Array(Job)),
  call("activeJobs", {}, Schema.Number),
  // Resolves only when pending/processing rows of every kind are gone and startup backfill scans are current.
  call("waitForIdleJobs", {}, Schema.Void),
  call("retryJob", { jobId: Text }, Schema.Boolean),
  call("runOcr", { itemId: Text }, Text),

  call("exportLibrary", { destination: Text, timezoneOffsetMinutes: Schema.Number }, ExportReport),
  call("importLibrary", { exportDirectory: Text }, ImportReport),
  call("importLinks", ImportLinksInput.fields, LinkImportReport),
  /** Deletes the items one importLinks call added, except those the user has touched since. */
  call("undoLinkImport", { batch: Text }, LinkImportUndo),
  call("lastLinkImport", {}, Schema.NullOr(LastLinkImport)),
  call("lastExport", {}, Schema.NullOr(LastExport)),
  call("librarySize", { refresh: Schema.Boolean }, Schema.Number),
  call("onboardingCompleted", {}, Schema.Boolean),
  call("completeOnboarding", {}, Schema.Void),

  call("webAccess", {}, WebAccess),
  call("setWebAccess", { enabled: Schema.Boolean }, WebAccess),
  /** Issues a new pairing link and signs out every browser paired with the old one. */
  call("resetWebAccess", {}, WebAccess),

  // Whether the user's AI tools may read the library, and save to it. See `agent.ts`.
  call("agentAccess", {}, AgentAccess),
  call("setAgentAccess", AgentAccess.fields, AgentAccess),

  Rpc.make("changes", { success: LibraryChange, stream: true }),
);

/**
 * What a paired browser may call. It leaves out every call that names a path on the
 * host's disk, the web access controls, and desktop process lifecycle, so a browser
 * cannot export to, import from, re-pair, or hold lifecycle calls open on the computer
 * it reaches.
 */
export const desktopOnlyRpcs = [
  "saveScreenshot",
  "waitForIdleJobs",
  "exportLibrary",
  "importLibrary",
  "webAccess",
  "setWebAccess",
  "resetWebAccess",
  "agentAccess",
  "setAgentAccess",
] as const;
export const WebLibraryRpcs = LibraryRpcs.omit(...desktopOnlyRpcs);

/** The library process sends this to main when it cannot open the library at all. */
export type LibraryCannotOpen = { type: "cannot-open"; message: string };
