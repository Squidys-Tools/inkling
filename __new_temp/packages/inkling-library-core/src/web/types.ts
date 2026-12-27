export type SafeEmbedKind = "iframe" | "video" | "audio";

export type SafeEmbedProvider =
  | "direct"
  | "loom"
  | "soundcloud"
  | "spotify"
  | "twitch"
  | "vimeo"
  | "youtube";

export interface SafeEmbedCandidate {
  kind: SafeEmbedKind;
  provider: SafeEmbedProvider;
  sourceUrl: string;
  embedUrl: string;
  title?: string;
}
