import { readFileSync } from "node:fs";
import { join } from "node:path";
import { deflateRawSync } from "node:zlib";

/** A file from the benchmark corpus, copied here so tests run from any directory. */
export const fixturePath = (name: string) => join(import.meta.dir, "fixtures", name);
export const fixture = (name: string) => readFileSync(fixturePath(name));

// A zip as EPUB writers make one: stored or deflated entries and a central directory.
// The reader never checks CRCs, so they are left zero.
export function zip(files: Record<string, string | Buffer>, method: 0 | 8 = 8) {
  const locals: Buffer[] = [];
  const directory: Buffer[] = [];
  let offset = 0;
  for (const [name, content] of Object.entries(files)) {
    const raw = Buffer.from(content);
    const data = method === 8 ? deflateRawSync(raw) : raw;
    const nameBytes = Buffer.from(name);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(method, 8);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(raw.length, 22);
    local.writeUInt16LE(nameBytes.length, 26);
    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(method, 10);
    central.writeUInt32LE(data.length, 20);
    central.writeUInt32LE(raw.length, 24);
    central.writeUInt16LE(nameBytes.length, 28);
    central.writeUInt32LE(offset, 42);
    locals.push(local, nameBytes, data);
    directory.push(central, nameBytes);
    offset += 30 + nameBytes.length + data.length;
  }
  const directoryBytes = Buffer.concat(directory);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(Object.keys(files).length, 8);
  end.writeUInt16LE(Object.keys(files).length, 10);
  end.writeUInt32LE(directoryBytes.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, directoryBytes, end]);
}

export const container = (path: string) => `<?xml version="1.0"?>
<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0">
  <rootfiles><rootfile full-path="${path}" media-type="application/oebps-package+xml"/></rootfiles>
</container>`;

export const opf = (metadata: string, manifest: string, guide = "") => `<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">${metadata}</metadata>
  <manifest>${manifest}</manifest>${guide}
</package>`;

/**
 * An ONNX model that takes a text model's inputs, ignores them, and holds its thread for some
 * hundreds of milliseconds multiplying one random matrix, written as the protobuf it is.
 */
export function slowTextModel({ size = 1500, rounds = 12 } = {}) {
  const varint = (value: number) => {
    const bytes: number[] = [];
    for (; value > 127; value = Math.floor(value / 128)) bytes.push((value % 128) | 128);
    return Buffer.from([...bytes, value]);
  };
  const number = (field: number, value: number) =>
    Buffer.concat([varint(field * 8), varint(value)]);
  const message = (field: number, ...parts: (string | Buffer)[]) => {
    const body = Buffer.concat(parts.map((part) => Buffer.from(part)));
    return Buffer.concat([varint(field * 8 + 2), varint(body.length), body]);
  };
  const [float, int64, integers] = [1, 7, 7];
  const node = (type: string, inputs: string[], output: string, ...attributes: Buffer[]) =>
    message(
      1,
      ...inputs.map((input) => message(1, input)),
      message(2, output),
      message(4, type),
      ...attributes,
    );
  const value = (field: number, name: string, type: number) =>
    message(field, message(1, name), message(2, message(1, number(1, type))));
  const output = "last_hidden_state";
  const step = (round: number) => (round === rounds ? output : `product${round}`);
  const shape = message(
    5,
    message(1, "shape"),
    number(8, size),
    number(8, size),
    number(20, integers),
  );
  const graph = [
    node("RandomUniform", [], step(0), shape),
    ...Array.from({ length: rounds }, (_, round) =>
      node("MatMul", [step(round), step(round)], step(round + 1)),
    ),
    message(2, "slow"),
    ...["input_ids", "token_type_ids", "attention_mask"].map((name) => value(11, name, int64)),
    value(12, output, float),
  ];
  const [irVersion, opset] = [8, 17];
  return Buffer.concat([number(1, irVersion), message(7, ...graph), message(8, number(2, opset))]);
}
