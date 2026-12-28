declare module "virtual:inkling-bom" {
  export interface SiteBomComponent {
    name: string;
    version: string;
    ecosystem: "rust" | "javascript" | "asset";
    license: string;
    url: string | null;
  }
  export interface SiteBomDocument {
    appVersion: string;
    summary: { total: number; rust: number; javascript: number; asset: number };
    components: SiteBomComponent[];
  }
  const bom: SiteBomDocument;
  export default bom;
}
