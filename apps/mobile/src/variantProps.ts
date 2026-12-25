import type { DemoItem } from "./demoData";

export type VariantProps = {
  items: DemoItem[];
  query: string;
  onQueryChange: (query: string) => void;
  onOpen: (item: DemoItem) => void;
};
