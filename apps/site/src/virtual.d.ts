declare module "virtual:latest-release" {
  const release: {
    version: string;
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
