declare module "virtual:latest-release" {
  const release: {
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
  } | null;
  export default release;
}

declare module "virtual:site-media" {
  const media: Record<
    string,
    { width: number; height: number; sources: { width: number; src: string }[] }
  >;
  export default media;
}
