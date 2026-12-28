// Shared browser + Bun WebAssembly streaming loader with synchronous handle access.

export interface WasmMemoryExports {
  readonly memory: WebAssembly.Memory;
  wasm_alloc(bytes: number): number;
  wasm_dealloc(ptr: number, bytes: number): void;
}

export interface WasmModuleHandle<T extends WasmMemoryExports> {
  readonly ready: () => T | null;
  readonly init: () => Promise<T | null>;
}

interface BunLike {
  file(url: URL): { arrayBuffer(): Promise<ArrayBuffer> };
}

/**
 * Loads a compiled `.wasm` binary once via streaming fetch in browsers (or direct disk
 * read in Bun test runtimes) and exposes both an async `init()` and a zero-cost
 * synchronous `ready()` accessor for hot animation loops.
 */
export function createWasmModule<T extends WasmMemoryExports>(
  browserUrl: string,
  localFileUrl: URL,
): WasmModuleHandle<T> {
  let loaded: T | null = null;
  let inflight: Promise<T | null> | null = null;

  const load = async (): Promise<T | null> => {
    if (loaded) return loaded;
    try {
      if (typeof WebAssembly === "undefined") return null;

      // Browser environment: stream directly from Vite-bundled static asset URL.
      if (typeof window !== "undefined" && typeof fetch === "function") {
        const response = fetch(browserUrl);
        if (typeof WebAssembly.instantiateStreaming === "function") {
          try {
            const { instance } = await WebAssembly.instantiateStreaming(response);
            loaded = instance.exports as unknown as T;
            return loaded;
          } catch {
            // Fall through to arrayBuffer instantiation when MIME type is not application/wasm.
          }
        }
        const res = await fetch(browserUrl);
        if (!res.ok) return null;
        const bytes = await res.arrayBuffer();
        const { instance } = await WebAssembly.instantiate(bytes);
        loaded = instance.exports as unknown as T;
        return loaded;
      }

      // Bun runtime / test environment: load the local `.wasm` file directly off disk.
      const bunRuntime = (globalThis as { Bun?: BunLike }).Bun;
      if (bunRuntime) {
        const bytes = await bunRuntime.file(localFileUrl).arrayBuffer();
        const { instance } = await WebAssembly.instantiate(bytes);
        loaded = instance.exports as unknown as T;
        return loaded;
      }

      return null;
    } catch {
      return null;
    }
  };

  return {
    ready: () => loaded,
    init: () => {
      if (loaded) return Promise.resolve(loaded);
      inflight ??= load();
      return inflight;
    },
  };
}
