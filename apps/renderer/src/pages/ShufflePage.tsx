import { useSearch } from "@tanstack/react-router";
import { ShuffleView } from "../shuffle/ShuffleView.tsx";

export function ShufflePage() {
  const { space } = useSearch({ from: "/shuffle" });
  return <ShuffleView spaceId={space ?? null} />;
}
