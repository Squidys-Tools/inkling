/** The most a ClientHello may take before the relay gives up on a connection: one TLS record. */
const maxClientHelloBytes = 5 + 16_384;

export type ClientHello =
  | { status: "incomplete" }
  | { status: "invalid" }
  | { status: "complete"; hostname: string | undefined };

/**
 * Reads the server name a browser asks for from the first TLS record of a
 * connection, without decrypting anything: the relay routes by it and passes
 * every byte on untouched. Every length is checked against the record, which
 * comes from anyone on the internet.
 */
export function readClientHello(bytes: Uint8Array): ClientHello {
  if (bytes.length < 5) return { status: "incomplete" };
  // A handshake record (22) from TLS 1.0 or later.
  if (bytes[0] !== 22 || bytes[1] !== 3) return { status: "invalid" };
  const recordLength = (bytes[3] << 8) | bytes[4];
  if (recordLength > maxClientHelloBytes - 5) return { status: "invalid" };
  if (bytes.length < 5 + recordLength) return { status: "incomplete" };
  const record = bytes.subarray(5, 5 + recordLength);

  // A ClientHello split over several records is legal and never sent by browsers.
  if (record.length < 4 || record[0] !== 1) return { status: "invalid" };
  const helloLength = (record[1] << 16) | (record[2] << 8) | record[3];
  if (helloLength > record.length - 4) return { status: "invalid" };
  const hello = record.subarray(4, 4 + helloLength);

  let at = 0;
  const has = (count: number) => at + count <= hello.length;
  const u8 = () => hello[at++];
  const u16 = () => {
    const value = (hello[at] << 8) | hello[at + 1];
    at += 2;
    return value;
  };
  const skip = (count: number) => {
    at += count;
  };
  skip(2 + 32); // version and random
  if (!has(1)) return { status: "invalid" };
  skip(u8()); // session id
  if (!has(2)) return { status: "invalid" };
  skip(u16()); // cipher suites
  if (!has(1)) return { status: "invalid" };
  skip(u8()); // compression methods
  if (at === hello.length) return { status: "complete", hostname: undefined };
  if (!has(2)) return { status: "invalid" };
  const extensionsLength = u16();
  const extensionsEnd = at + extensionsLength;
  if (extensionsEnd > hello.length) return { status: "invalid" };
  while (at + 4 <= extensionsEnd) {
    const type = u16();
    const length = u16();
    const end = at + length;
    if (end > extensionsEnd) return { status: "invalid" };
    if (type === 0) {
      // server_name: a list holding one host_name (type 0) entry.
      const listEnd = at + 2 + ((hello[at] << 8) | hello[at + 1]);
      skip(2);
      if (listEnd > end || at + 3 > listEnd || u8() !== 0) return { status: "invalid" };
      const nameLength = u16();
      if (nameLength === 0 || at + nameLength > listEnd) return { status: "invalid" };
      const hostname = new TextDecoder().decode(hello.subarray(at, at + nameLength));
      return { status: "complete", hostname: hostname.toLowerCase() };
    }
    at = end;
  }
  return { status: "complete", hostname: undefined };
}
