import { expect, test } from "bun:test";
import { captureClientHello } from "./client-hello.test-helper.ts";
import { readClientHello } from "./sni.ts";

test("the server name comes from a real ClientHello, whole or not yet", async () => {
  const hello = await captureClientHello("Lib.Relay.Test");
  expect(readClientHello(hello)).toEqual({ status: "complete", hostname: "lib.relay.test" });
  expect(readClientHello(hello.subarray(0, 3))).toEqual({ status: "incomplete" });
  expect(readClientHello(hello.subarray(0, hello.length - 1))).toEqual({ status: "incomplete" });

  const unnamed = await captureClientHello();
  expect(readClientHello(unnamed)).toEqual({ status: "complete", hostname: undefined });
});

test("anything but a ClientHello whose lengths fit is refused", async () => {
  expect(readClientHello(Buffer.from("GET / HTTP/1.1\r\n\r\n"))).toEqual({ status: "invalid" });
  // A record longer than TLS allows.
  expect(readClientHello(Uint8Array.of(22, 3, 1, 0x7f, 0xff))).toEqual({ status: "invalid" });
  // A server name longer than its extension.
  const hello = Buffer.from(await captureClientHello("lib.relay.test"));
  const name = hello.indexOf("lib.relay.test");
  hello.writeUInt16BE(0x0fff, name - 2);
  expect(readClientHello(hello)).toEqual({ status: "invalid" });
  // A server name longer than the list that holds it.
  hello.writeUInt16BE("lib.relay.test".length, name - 2);
  hello.writeUInt16BE(4, name - 5);
  expect(readClientHello(hello)).toEqual({ status: "invalid" });
});
