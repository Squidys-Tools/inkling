// Three structurally different inkling iOS library variants, switched by the floating prototype bar.
import { useMemo, useState } from "react";
import { StatusBar } from "expo-status-bar";

import { demoItems, matchesQuery, type DemoItem } from "./demoData";
import { DetailSheet, PrototypeSwitcher, ScreenFrame } from "./shared";
import { InkGrid } from "./variants/InkGrid";
import { Shelf } from "./variants/Shelf";
import { Timeline } from "./variants/Timeline";

const statusBarStyle = "light";

const variants = [
  { name: "Ink grid", component: InkGrid },
  { name: "Shelf", component: Shelf },
  { name: "Timeline", component: Timeline },
];

export default function App() {
  const [variantIndex, setVariantIndex] = useState(0);
  const [query, setQuery] = useState("");
  const [selectedItem, setSelectedItem] = useState<DemoItem | null>(null);

  const items = useMemo(() => demoItems.filter((item) => matchesQuery(item, query)), [query]);
  const Variant = variants[variantIndex].component;

  return (
    <ScreenFrame>
      {/* oxlint-disable-next-line react/style-prop-object -- expo-status-bar takes a literal style name, not a React Native style object. */}
      <StatusBar style={statusBarStyle} />
      <Variant items={items} query={query} onQueryChange={setQuery} onOpen={setSelectedItem} />
      <DetailSheet item={selectedItem} onClose={() => setSelectedItem(null)} />
      <PrototypeSwitcher
        index={variantIndex}
        names={variants.map((variant) => variant.name)}
        onChange={setVariantIndex}
      />
    </ScreenFrame>
  );
}
