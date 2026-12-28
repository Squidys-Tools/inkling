import searchWasmUrl from "../wasm/inkling_search_wasm.wasm?url";
import { createWasmModule, type WasmMemoryExports } from "./loader.ts";

interface SearchExports extends WasmMemoryExports {
  search_index_new(): number;
  search_index_free(ptr: number): void;
  search_index_clear(ptr: number): void;
  search_index_remove(ptr: number, slot: number): void;
  search_index_upsert(
    ptr: number,
    slot: number,
    recencyRank: number,
    titlePtr: number,
    titleLen: number,
    textPtr: number,
    textLen: number,
  ): void;
  search_index_query(
    ptr: number,
    queryPtr: number,
    queryLen: number,
    limit: number,
    outSlotsPtr: number,
    outLen: number,
  ): number;
}

const mod = createWasmModule<SearchExports>(
  searchWasmUrl,
  new URL("../wasm/inkling_search_wasm.wasm", import.meta.url),
);

export const initSearchWasm = () => mod.init().then((m) => m !== null);
export const isSearchWasmReady = () => mod.ready() !== null;

const encoder = new TextEncoder();

const registry =
  typeof FinalizationRegistry !== "undefined"
    ? new FinalizationRegistry<number>((ptr) => {
        const exports = mod.ready();
        if (exports && ptr !== 0) exports.search_index_free(ptr);
      })
    : null;

/**
 * Client-side Rust/WASM full-text + BM25 + Damerau-Levenshtein typo-tolerant search index
 * for Inkling's embedded browser `/demo/`.
 */
export class WasmDemoSearchIndex {
  private ptr: number;

  private constructor(ptr: number) {
    this.ptr = ptr;
    registry?.register(this, ptr, this);
  }

  static tryCreate(): WasmDemoSearchIndex | null {
    const exports = mod.ready();
    if (!exports) {
      void mod.init();
      return null;
    }
    const ptr = exports.search_index_new();
    if (ptr === 0) return null;
    return new WasmDemoSearchIndex(ptr);
  }

  clear() {
    const exports = mod.ready();
    if (exports && this.ptr !== 0) exports.search_index_clear(this.ptr);
  }

  remove(slot: number) {
    const exports = mod.ready();
    if (exports && this.ptr !== 0) exports.search_index_remove(this.ptr, slot >>> 0);
  }

  upsert(slot: number, recencyRank: number, title: string, text: string) {
    const exports = mod.ready();
    if (!exports || this.ptr === 0) return;
    const titleBytes = encoder.encode(title);
    const textBytes = encoder.encode(text);
    const titlePtr = titleBytes.length > 0 ? exports.wasm_alloc(titleBytes.length) : 0;
    const textPtr = textBytes.length > 0 ? exports.wasm_alloc(textBytes.length) : 0;
    try {
      if (titlePtr !== 0) {
        new Uint8Array(exports.memory.buffer, titlePtr, titleBytes.length).set(titleBytes);
      }
      if (textPtr !== 0) {
        new Uint8Array(exports.memory.buffer, textPtr, textBytes.length).set(textBytes);
      }
      exports.search_index_upsert(
        this.ptr,
        slot >>> 0,
        recencyRank >>> 0,
        titlePtr,
        titleBytes.length,
        textPtr,
        textBytes.length,
      );
    } finally {
      if (titlePtr !== 0) exports.wasm_dealloc(titlePtr, titleBytes.length);
      if (textPtr !== 0) exports.wasm_dealloc(textPtr, textBytes.length);
    }
  }

  search(query: string, limit: number): Uint32Array {
    const exports = mod.ready();
    const safeLimit = Math.max(0, Math.trunc(limit));
    if (!exports || this.ptr === 0 || safeLimit === 0) return new Uint32Array(0);

    const queryBytes = encoder.encode(query);
    const queryPtr = queryBytes.length > 0 ? exports.wasm_alloc(queryBytes.length) : 0;
    const outPtr = exports.wasm_alloc(safeLimit * 4);
    try {
      if (queryPtr !== 0) {
        new Uint8Array(exports.memory.buffer, queryPtr, queryBytes.length).set(queryBytes);
      }
      const count = exports.search_index_query(
        this.ptr,
        queryPtr,
        queryBytes.length,
        safeLimit,
        outPtr,
        safeLimit,
      );
      const result = new Uint32Array(count);
      result.set(new Uint32Array(exports.memory.buffer, outPtr, count));
      return result;
    } finally {
      if (queryPtr !== 0) exports.wasm_dealloc(queryPtr, queryBytes.length);
      exports.wasm_dealloc(outPtr, safeLimit * 4);
    }
  }

  dispose() {
    if (this.ptr === 0) return;
    registry?.unregister(this);
    const exports = mod.ready();
    if (exports) exports.search_index_free(this.ptr);
    this.ptr = 0;
  }
}
