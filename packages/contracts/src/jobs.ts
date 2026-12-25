import { Schema } from "effect";
import { Rpc, RpcGroup } from "effect/rpc";

// The worker process is stateless compute. The library process owns the queue
// and every write; it resolves asset paths inside the library before sending
// them, because bytes cross this boundary as base64 and originals can be 50 MB.

export const TEXT_MODEL = "nomic-embed-text-v1.5";
export const TEXT_DIMENSION = 768;

// The suffix marks vectors made with sharp's resize. Older image vectors carry another
// name, so search skips them and startup queues them to be embedded again.
export const IMAGE_MODEL = "nomic-embed-vision-v1.5-sharp";
export const IMAGE_DIMENSION = 768;

// ORT_DISABLE_TELEMETRY: onnxruntime decides once, as it first starts, so it must be set at fork.
// UV_THREADPOOL_SIZE: libuv's default four threads are shared by sharp, file reads, DNS and the
// zlib that decodes page bodies, so image jobs held a download past its 15 s budget. Keep it
// above the lanes in `jobLanesLayer`.
export const WORKER_ENVIRONMENT = { ORT_DISABLE_TELEMETRY: "1", UV_THREADPOOL_SIZE: "16" };

// dev:app sets this to one machine-wide cache so each worktree does not download
// the same immutable models.
export const SHARED_MODEL_CACHE_ENVIRONMENT = "INKLING_SHARED_MODEL_CACHE";

export class WorkerError extends Schema.TaggedError<WorkerError>()("WorkerError", {
  message: Schema.String,
  // Trying again would fail the same way, so the job stops at once.
  permanent: Schema.optional(Schema.Boolean),
}) {}

/** Image bytes inspection has proved not to be a readable image; import or runtime failures are plain errors. */
export class UnsupportedImageError extends Error {
  readonly permanent = true;
  constructor(cause: unknown) {
    super(cause instanceof Error ? cause.message : String(cause));
    this.name = "UnsupportedImageError";
  }
}

const Text = Schema.String;
const Path = { path: Text };

/** A WebP card image and the oriented size of what it was made from. */
export const Thumbnail = Schema.Struct({
  bytes: Schema.Uint8Array,
  width: Schema.NullOr(Schema.Number),
  height: Schema.NullOr(Schema.Number),
});
export type Thumbnail = typeof Thumbnail.Type;

/** An image's five most common colors, and the share of its pixels each color family covers. */
export const ImageColors = Schema.Struct({
  palette: Schema.Array(Text),
  colors: Schema.Array(Schema.Struct({ family: Text, coverage: Schema.Number })),
});
export type ImageColors = typeof ImageColors.Type;

const Embedding = Schema.Struct({
  model: Text,
  bytes: Schema.Uint8Array,
  dimension: Schema.Number,
});

/** What reading a PDF reports, in order: progress, the page-one thumbnail, then its text. */
export const PdfEvent = Schema.Union([
  Schema.TaggedStruct("Progress", { current: Schema.Number, total: Schema.Number, message: Text }),
  Schema.TaggedStruct("FirstPage", { thumbnail: Thumbnail }),
  Schema.TaggedStruct("Text", { text: Text, engine: Text, pageCount: Schema.Number }),
]);
export type PdfEvent = typeof PdfEvent.Type;

const ImageDimensions = Schema.Struct({ url: Text, width: Schema.Number, height: Schema.Number });
const SafeEmbed = Schema.Struct({
  kind: Schema.Literals(["iframe", "video", "audio"]),
  provider: Schema.Literals([
    "direct",
    "loom",
    "soundcloud",
    "spotify",
    "twitch",
    "vimeo",
    "youtube",
  ]),
  sourceUrl: Text,
  embedUrl: Text,
  title: Schema.optional(Text),
});
const XVerified = Schema.Literals(["blue", "business", "government"]);
/** A span of a post's text in UTF-16 code units, so a renderer can slice it directly. */
const XPostEntity = Schema.Struct({
  kind: Schema.Literals(["url", "mention", "hashtag", "cashtag"]),
  start: Schema.Number,
  end: Schema.Number,
  url: Schema.optional(Text),
});
/** A photo, or a video's or GIF's poster. `path` is the library's copy once downloaded. */
const XPostMedia = Schema.Struct({
  kind: Schema.Literals(["photo", "video", "gif"]),
  url: Text,
  width: Schema.Number,
  height: Schema.Number,
  alt: Schema.optional(Text),
  durationSeconds: Schema.optional(Schema.Number),
  path: Schema.optional(Text),
});
const XPostAuthor = {
  authorName: Schema.optional(Text),
  authorHandle: Schema.optional(Text),
  verified: Schema.optional(XVerified),
  avatarUrl: Schema.optional(Text),
  avatarPath: Schema.optional(Text),
  squareAvatar: Schema.optional(Schema.Boolean),
};
const XQuotedPost = Schema.Struct({
  postId: Text,
  postUrl: Text,
  ...XPostAuthor,
  text: Text,
  entities: Schema.optional(Schema.Array(XPostEntity)),
  media: Schema.optional(Schema.Array(XPostMedia)),
  publishedDate: Schema.optional(Schema.NullOr(Text)),
});
const XPostLinkCard = Schema.Struct({
  url: Text,
  domain: Schema.optional(Text),
  title: Schema.optional(Text),
  description: Schema.optional(Text),
  imageUrl: Schema.optional(Text),
  imageWidth: Schema.optional(Schema.Number),
  imageHeight: Schema.optional(Schema.Number),
  imagePath: Schema.optional(Text),
  // summary_large_image: the picture spans the card instead of sitting beside its text.
  large: Schema.Boolean,
});
const XPostPoll = Schema.Struct({
  choices: Schema.Array(Schema.Struct({ label: Text, votes: Schema.optional(Schema.Number) })),
  endsAt: Schema.optional(Text),
  final: Schema.Boolean,
});
// Everything after `width` comes from the post's own page, and is absent when only oEmbed answered.
export const XPost = Schema.Struct({
  provider: Schema.Literal("x"),
  postUrl: Text,
  postId: Text,
  embedHtml: Schema.optional(Text),
  authorUrl: Schema.optional(Text),
  text: Schema.optional(Text),
  publishedDate: Schema.optional(Schema.NullOr(Text)),
  width: Schema.optional(Schema.NullOr(Schema.Number)),
  ...XPostAuthor,
  entities: Schema.optional(Schema.Array(XPostEntity)),
  media: Schema.optional(Schema.Array(XPostMedia)),
  quote: Schema.optional(XQuotedPost),
  linkCard: Schema.optional(XPostLinkCard),
  poll: Schema.optional(XPostPoll),
  replyTo: Schema.optional(
    Schema.Struct({ postId: Schema.optional(Text), handle: Schema.optional(Text) }),
  ),
});
export type XPost = typeof XPost.Type;
export type XPostEntity = typeof XPostEntity.Type;
export type XPostMedia = typeof XPostMedia.Type;
export type XQuotedPost = typeof XQuotedPost.Type;
export type XPostLinkCard = typeof XPostLinkCard.Type;
export type XPostPoll = typeof XPostPoll.Type;
export type XVerified = typeof XVerified.Type;

export const BookInfo = Schema.Struct({
  isbn: Schema.optional(Text),
  coverUrls: Schema.Array(Text),
  pages: Schema.optional(Schema.Number),
});

/** What an EPUB's package file says, and its cover as a card thumbnail when it has one. */
export const EpubBook = Schema.Struct({
  title: Text,
  author: Text,
  description: Text,
  isbn: Schema.NullOr(Text),
  pages: Schema.NullOr(Schema.Number),
  cover: Schema.NullOr(Thumbnail),
});
export type EpubBook = typeof EpubBook.Type;

export const UrlArticle = Schema.Struct({
  sourceUrl: Text,
  fetchedUrl: Text,
  canonicalUrl: Text,
  title: Text,
  description: Text,
  author: Text,
  publishedDate: Schema.NullOr(Text),
  html: Text,
  text: Text,
  imageUrls: Schema.Array(Text),
  imageDimensions: Schema.Array(ImageDimensions),
  safeEmbeds: Schema.Array(SafeEmbed),
  extractor: Schema.Literals(["defuddle", "fallback"]),
  social: Schema.optional(XPost),
  book: Schema.optional(BookInfo),
});
export type UrlArticle = typeof UrlArticle.Type;

const call = <
  const Tag extends string,
  Payload extends Schema.Struct.Fields,
  Success extends Schema.Top,
>(
  tag: Tag,
  payload: Payload,
  success: Success,
) => Rpc.make(tag, { payload, success, error: WorkerError });

export const WorkerRpcs = RpcGroup.make(
  call("recognizeImage", Path, Text),
  Rpc.make("readPdf", {
    payload: { ...Path, firstPageThumbnail: Schema.Boolean },
    success: PdfEvent,
    error: WorkerError,
    stream: true,
  }),
  call("pdfThumbnail", Path, Thumbnail),
  call("imageThumbnail", Path, Thumbnail),
  call("imagePalette", Path, ImageColors),
  // Null when neither the system thumbnailer nor a local decoder can read the video.
  call("videoPoster", Path, Schema.NullOr(Thumbnail)),
  call("embedText", { text: Text }, Embedding),
  call("embedImage", Path, Embedding),
  // Never downloads models: a search must not wait on, or cause, network use.
  call("embedQuery", { text: Text }, Schema.Array(Schema.Number)),
  call("extractUrl", { url: Text }, UrlArticle),
  // Only X's image CDN; null when it answers without an image, so the job does not retry it.
  call("downloadXMedia", { url: Text }, Schema.NullOr(Schema.Uint8Array)),
  // Any public host, for a saved page's own pictures; null as for downloadXMedia.
  call("downloadArticleImage", { url: Text }, Schema.NullOr(Schema.Uint8Array)),
  // Any public host, for an image a person saves from a page.
  call(
    "downloadImage",
    { url: Text },
    Schema.Struct({ fileName: Text, mimeType: Text, bytes: Schema.Uint8Array }),
  ),
  call("readEpub", Path, EpubBook),
  // Null when the URL answers without an image, so the job moves on to the next candidate.
  call("bookCover", { url: Text }, Schema.NullOr(Thumbnail)),
);

// Windows and macOS posters come from the shell thumbnailer, which only main can reach,
// so the worker asks over its parent port. Ids are unique across worker restarts, so a
// reply meant for a dead worker cannot answer a new worker's request.
export type ShellThumbnailRequest = {
  type: "shell-thumbnail";
  id: string;
  path: string;
  edge: number;
};
export type ShellThumbnailReply = {
  type: "shell-thumbnail";
  id: string;
  png: Uint8Array | null;
};
