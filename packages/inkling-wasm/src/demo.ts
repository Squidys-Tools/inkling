import initDemoWasm, {
  mount_rune_island,
  type JsIslandHandle,
} from "../demo/inkling_demo_wasm.js";
import demoWasmUrl from "../demo/inkling_demo_wasm_bg.wasm?url";

export const DEMO_ISLAND_NAME = "inkling-demo";

export type DemoThemeMode = "dark" | "light" | "dark-high-contrast" | "light-high-contrast";

export interface DemoIslandProps {
  theme?: DemoThemeMode;
}

export type { JsIslandHandle };

let demoReady: Promise<unknown> | null = null;

/** Initializes the Rust/WASM Anomaly Rune Inkling demo module once per page load. */
export function initDemoIslandWasm(): Promise<unknown> {
  demoReady ??= initDemoWasm({ module_or_path: demoWasmUrl }).catch((err: unknown) => {
    demoReady = null;
    throw err;
  });
  return demoReady;
}

/** Mounts the Rust Anomaly Rune `"inkling-demo"` island into `container`. */
export async function mountDemoIsland(
  container: HTMLElement,
  props: DemoIslandProps = {},
): Promise<JsIslandHandle> {
  await initDemoIslandWasm();
  return mount_rune_island(container, DEMO_ISLAND_NAME, JSON.stringify(props));
}
