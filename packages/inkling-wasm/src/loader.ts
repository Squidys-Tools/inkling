// Shared browser + Bun WebAssembly loader with strict initialization (no silent fallbacks).

export interface WasmMemoryExports {
  readonly memory: WebAssembly.Memory;
  wasm_alloc(bytes: number): number;
  wasm_dealloc(ptr: number, bytes: number): void;
}

export interface WasmModuleHandle<T extends WasmMemoryExports> {
  readonly ready: () => boolean;
  readonly require: () => T;
  readonly init: () => Promise<T>;
}

interface BunLike {
  file(url: URL): { arrayBuffer(): Promise<ArrayBuffer> };
}

interface NodeFsSync {
  readFileSync(path: URL): Uint8Array;
}

interface ProcessWithBuiltin {
  getBuiltinModule?: (id: string) => unknown;
}

function loadSyncInBun<T extends WasmMemoryExports>(localFileUrl: URL): T | null {
  if (typeof window !== "undefined") return null;
  const bunRuntime = (globalThis as { Bun?: BunLike }).Bun;
  if (!bunRuntime) return null;
  // In Bun test/CLI runtimes, read the compiled `.wasm` off disk synchronously so
  // synchronous unit tests run the real Rust/WASM module without any JS fallback.
  const proc = (globalThis as { process?: ProcessWithBuiltin }).process;
  const fs = proc?.getBuiltinModule?.("node:fs") as NodeFsSync | undefined;
  if (!fs) return null;
  const bytes = fs.readFileSync(localFileUrl);
  const compiled = new WebAssembly.Module(bytes as BufferSource);
  const instance = new WebAssembly.Instance(compiled);
  return instance.exports as unknown as T;
}

/**
 * Loads a compiled `.wasm` binary once via streaming fetch in browsers (or direct disk
 * read in Bun test runtimes). Throws loudly on any load failure or uninitialized access;
 * never falls back silently to JavaScript.
 */
export function createWasmModule<T extends WasmMemoryExports>(
  name: string,
  browserUrl: string,
  localFileUrl: URL,
): WasmModuleHandle<T> {
  let loaded: T | null = null;
  let inflight: Promise<T> | null = null;

  const load = async (): Promise<T> => {
    if (loaded) return loaded;
    if (typeof WebAssembly === "undefined") {
      throw new Error(`WebAssembly is unavailable; cannot load ${name}`);
    }

    // Browser environment: stream directly from Vite-bundled static asset URL.
    if (typeof window !== "undefined" && typeof fetch === "function") {
      const response = await fetch(browserUrl);
      if (!response.ok) {
        throw new Error(
          `Failed to fetch WASM module ${name} from ${browserUrl}: HTTP ${response.status}`,
        );
      }
      const contentType = response.headers.get("content-type") ?? "";
      if (
        typeof WebAssembly.instantiateStreaming === "function" &&
        contentType.includes("application/wasm")
      ) {
        const { instance } = await WebAssembly.instantiateStreaming(response);
        loaded = instance.exports as unknown as T;
        return loaded;
      }
      const bytes = await response.arrayBuffer();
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

    throw new Error(`Unsupported runtime for WASM module ${name}; cannot instantiate`);
  };

  return {
    ready: () => loaded !== null,
    require: () => {
      if (loaded) return loaded;
      const syncLoaded = loadSyncInBun<T>(localFileUrl);
      if (syncLoaded) {
        loaded = syncLoaded;
        return syncLoaded;
      }
      throw new Error(
        `WASM module ${name} is not initialized; await its init function before calling`,
      );
    },
    init: () => {
      if (loaded) return Promise.resolve(loaded);
      if (!inflight) {
        inflight = load().catch((err) => {
          inflight = null;
          throw err;
        });
      }
      return inflight;
    },
  };
}
