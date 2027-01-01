declare module "virtual:latest-release" {
  export interface ReleaseChannelAssetInfo {
    version: string;
    tag: string;
    channel: "stable" | "nightly";
    published: string;
    windows: string | null;
    mac: string | null;
    appImage: string | null;
    deb: string | null;
    megabytes: {
      windows: number | null;
      mac: number | null;
      appImage: number | null;
      deb: number | null;
    };
  }

  const releaseChannels: {
    stable: ReleaseChannelAssetInfo | null;
    beta: ReleaseChannelAssetInfo | null;
    defaultChannel: "stable" | "beta";
  };
  export default releaseChannels;
}

declare module "virtual:site-media" {
  const media: Record<
    string,
    { width: number; height: number; sources: { width: number; src: string }[] }
  >;
  export default media;
}

declare module "*?url&no-inline" {
  const url: string;
  export default url;
}
