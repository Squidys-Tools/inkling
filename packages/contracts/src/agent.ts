import { Schema } from "effect";
import { Rpc, RpcGroup } from "effect/rpc";
import { ITEM_KINDS } from "./item-kinds.ts";

/**
 * What a user's own AI tools and the `inkling` command may ask of a library. It is a
 * contract of its own, far narrower than `LibraryRpcs`: nothing here edits or deletes,
 * and the library refuses every call whose switch is off.
 */

/** The most items one call answers. There is no call that answers a whole library. */
export const agentPageLimit = 50;
/** The most of one item's text a call answers; `textOffset` asks for the next part. */
export const agentTextPage = 20_000;

/** The two switches in Settings, both off until the user turns them on. */
export const AgentAccess = Schema.Struct({ read: Schema.Boolean, save: Schema.Boolean });
export type AgentAccess = typeof AgentAccess.Type;

export class AgentError extends Schema.TaggedError<AgentError>()("AgentError", {
  message: Schema.String,
  reason: Schema.Literals(["read-off", "save-off", "busy", "not-found", "failed"]),
}) {}

const Text = Schema.String;
const OptionalText = Schema.optional(Schema.String);
const OptionalNumber = Schema.optional(Schema.Number);
const Kind = Schema.Literals(ITEM_KINDS);

/** Narrows a search or a list. `since` and `until` are save times in epoch milliseconds. */
export const agentFilters = {
  kind: Schema.optional(Kind),
  spaceId: OptionalText,
  since: OptionalNumber,
  until: OptionalNumber,
};

export const AgentItemSummary = Schema.Struct({
  id: Text,
  kind: Kind,
  title: Text,
  url: Schema.NullOr(Text),
  excerpt: Text,
  savedAt: Schema.Number,
});
export type AgentItemSummary = typeof AgentItemSummary.Type;

export const AgentItem = Schema.Struct({
  ...AgentItemSummary.fields,
  /** The user's own note on the item. */
  note: Text,
  /** One part of the item's words, as plain text or a note's markdown. */
  text: Text,
  textOffset: Schema.Number,
  textLength: Schema.Number,
  nextTextOffset: Schema.NullOr(Schema.Number),
  attribution: Schema.NullOr(Text),
  spaces: Schema.Array(Text),
  /** The file the item keeps, if it keeps one. */
  file: Schema.NullOr(Schema.Struct({ name: Text })),
  hasImage: Schema.Boolean,
});
export type AgentItem = typeof AgentItem.Type;

export const AgentSpace = Schema.Struct({
  id: Text,
  name: Text,
  /** A saved search, whose items change as the library does. */
  smart: Schema.Boolean,
  /** Null for a Smart Space, which is only counted by running it. */
  itemCount: Schema.NullOr(Schema.Number),
});
export type AgentSpace = typeof AgentSpace.Type;

/** A file crosses the connection as bytes, so no caller needs a path into the library. */
export const AgentFile = Schema.Struct({
  fileName: Text,
  mimeType: Text,
  bytes: Schema.Uint8Array,
});
export type AgentFile = typeof AgentFile.Type;

export const AgentSaved = Schema.Struct({
  id: Text,
  /** `existing` when the library already had it, `restored` when it was in the Trash. */
  status: Schema.Literals(["created", "existing", "restored"]),
});
export type AgentSaved = typeof AgentSaved.Type;

const call = <
  const Tag extends string,
  Payload extends Schema.Struct.Fields,
  Success extends Schema.Top,
>(
  tag: Tag,
  payload: Payload,
  success: Success,
) => Rpc.make(tag, { payload, success, error: AgentError });

export const AgentRpcs = RpcGroup.make(
  call(
    "agentSearch",
    { query: Text, limit: OptionalNumber, ...agentFilters },
    Schema.Struct({ items: Schema.Array(AgentItemSummary) }),
  ),
  // Newest saved first.
  call(
    "agentList",
    { cursor: OptionalText, limit: OptionalNumber, ...agentFilters },
    Schema.Struct({ items: Schema.Array(AgentItemSummary), next: Schema.NullOr(Text) }),
  ),
  call("agentItem", { id: Text, textOffset: OptionalNumber }, AgentItem),
  /** The item's thumbnail, sized for a model to look at. */
  call("agentImage", { id: Text }, AgentFile),
  /** The file the item keeps, whole. */
  call("agentFile", { id: Text }, AgentFile),
  call("agentSpaces", {}, Schema.Array(AgentSpace)),

  call("agentSaveLink", { url: Text, title: OptionalText }, AgentSaved),
  call("agentSaveNote", { text: Text, title: OptionalText }, AgentSaved),
  call("agentSaveQuote", { text: Text, attribution: OptionalText, url: OptionalText }, AgentSaved),
  call("agentSaveFile", { fileName: Text, bytes: Schema.Uint8Array }, AgentSaved),
);
