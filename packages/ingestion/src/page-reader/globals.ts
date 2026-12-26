// What the reader uses of the web's own objects, which a bare JavaScript engine lacks. The
// service's parser does the work, so an address reads the same there as here.

/** An address's parts in the order of `parts`, or undefined for text that is none. */
declare const parseUrl: (
  address: string,
  base: string | undefined,
  part: string | undefined,
  value: string | undefined,
) => string[] | undefined;

const parts = [
  "href",
  "protocol",
  "username",
  "password",
  "host",
  "hostname",
  "port",
  "pathname",
  "search",
  "hash",
  "origin",
] as const;
type Part = (typeof parts)[number];

const encode = (text: string) =>
  encodeURIComponent(text)
    .replace(/%20/gu, "+")
    .replace(/[!'()~]/gu, (mark) => `%${mark.charCodeAt(0).toString(16).toUpperCase()}`);

/** Undoes percent-encoding a run at a time, so one bad run does not spoil the rest. */
const decode = (text: string) =>
  text.replace(/\+/gu, " ").replace(/(?:%[0-9a-f]{2})+/giu, (run) => {
    try {
      return decodeURIComponent(run);
    } catch {
      return "\ufffd";
    }
  });

class SearchParams {
  #pairs: [string, string][];
  #changed: (search: string) => void;

  constructor(from: unknown = "", changed: (search: string) => void = () => {}) {
    this.#changed = changed;
    if (typeof from === "object" && from !== null) {
      const pairs = Symbol.iterator in from ? [...(from as Iterable<[string, string]>)] : null;
      this.#pairs = (pairs ?? Object.entries(from)).map(([name, value]) => [name, String(value)]);
      return;
    }
    this.#pairs = String(from)
      .replace(/^\?/u, "")
      .split("&")
      .filter(Boolean)
      .map((pair) => {
        const at = pair.indexOf("=");
        return at < 0
          ? [decode(pair), ""]
          : [decode(pair.slice(0, at)), decode(pair.slice(at + 1))];
      });
  }
  #change(pairs: [string, string][]) {
    this.#pairs = pairs;
    this.#changed(this.toString());
  }
  get size() {
    return this.#pairs.length;
  }
  get(name: string) {
    return this.#pairs.find(([key]) => key === name)?.[1] ?? null;
  }
  getAll(name: string) {
    return this.#pairs.filter(([key]) => key === name).map(([, value]) => value);
  }
  has(name: string) {
    return this.#pairs.some(([key]) => key === name);
  }
  append(name: string, value: string) {
    this.#change([...this.#pairs, [name, String(value)]]);
  }
  set(name: string, value: string) {
    const at = this.#pairs.findIndex(([key]) => key === name);
    if (at < 0) return this.append(name, value);
    const others = this.#pairs.filter(([key], index) => key !== name || index === at);
    this.#change(others.map((pair) => (pair[0] === name ? [name, String(value)] : pair)));
  }
  delete(name: string) {
    this.#change(this.#pairs.filter(([key]) => key !== name));
  }
  forEach(each: (value: string, name: string) => void) {
    for (const [name, value] of this.#pairs) each(value, name);
  }
  keys() {
    return this.#pairs.map(([name]) => name)[Symbol.iterator]();
  }
  values() {
    return this.#pairs.map(([, value]) => value)[Symbol.iterator]();
  }
  entries() {
    return this.#pairs[Symbol.iterator]();
  }
  [Symbol.iterator]() {
    return this.entries();
  }
  toString() {
    return this.#pairs.map(([name, value]) => `${encode(name)}=${encode(value)}`).join("&");
  }
}

class Address {
  #parts: string[];
  #searchParams: SearchParams | undefined;

  constructor(address: unknown, base?: unknown) {
    const parsed = parseUrl(
      String(address),
      base === undefined ? undefined : String(base),
      undefined,
      undefined,
    );
    if (!parsed) throw new TypeError("Invalid URL");
    this.#parts = parsed;
  }
  static canParse(address: unknown, base?: unknown) {
    return Address.parse(address, base) !== null;
  }
  static parse(address: unknown, base?: unknown) {
    try {
      return new Address(address, base);
    } catch {
      return null;
    }
  }
  static part(address: Address, part: Part) {
    return address.#parts[parts.indexOf(part)]!;
  }
  static change(address: Address, part: Part, value: string) {
    const changed = parseUrl(Address.part(address, "href"), undefined, part, value);
    if (!changed) throw new TypeError("Invalid URL");
    address.#parts = changed;
    if (part === "href" || part === "search") address.#searchParams = undefined;
  }
  get searchParams() {
    return (this.#searchParams ??= new SearchParams(Address.part(this, "search"), (search) => {
      const kept = this.#searchParams;
      Address.change(this, "search", search);
      this.#searchParams = kept;
    }));
  }
  toString() {
    return Address.part(this, "href");
  }
  toJSON() {
    return Address.part(this, "href");
  }
}
for (const part of parts)
  Object.defineProperty(Address.prototype, part, {
    get(this: Address) {
      return Address.part(this, part);
    },
    ...(part !== "origin" && {
      set(this: Address, value: unknown) {
        Address.change(this, part, String(value));
      },
    }),
    enumerable: true,
  });

const base64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/** Reads well-formed base64, which is all that the HTML parser's own tables are. */
function atob(encoded: string) {
  let decoded = "";
  let bits = 0;
  let held = 0;
  for (const letter of encoded) {
    const value = base64.indexOf(letter);
    if (value < 0) continue;
    bits = ((bits << 6) | value) & 0xffff;
    held += 6;
    if (held < 8) continue;
    held -= 8;
    decoded += String.fromCharCode((bits >> held) & 255);
  }
  return decoded;
}

const quiet = () => {};
Object.assign(globalThis, {
  URL: Address,
  URLSearchParams: SearchParams,
  atob,
  // Defuddle reports what it recovers from here, and nobody reads it.
  console: { log: quiet, info: quiet, warn: quiet, error: quiet, debug: quiet },
  // For the one format asked for, of a CSS length: at most six decimals and no grouping.
  Intl: {
    NumberFormat: class {
      format(value: number) {
        return String(Number(value.toFixed(6)));
      }
    },
  },
});
