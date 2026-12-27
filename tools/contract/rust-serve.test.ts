// Holds a self-hosted library on the Rust service (`--serve`) to `packages/library/src/serve.ts`:
// the same flags, the same words on the terminal and the same address. Needs the Rust binary: set
// INKLING_RUST_LIBRARY to it, as CI and check:changed do.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { mkdtemp } from "node:fs/promises";
import { createServer, type AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { LibraryServedElsewhere } from "../../apps/desktop/src/service/handshake.ts";
import { ask, binary, clearAway, dial, open, until } from "./services.ts";

const script = resolve(import.meta.dir, "../../packages/library/src/serve.ts");
const programs = {
  typescript: [process.execPath, "--preload", join(import.meta.dir, "mac-sqlite.ts"), script],
  rust: [binary ?? "", "--serve", "--app-version", "0.0.0"],
};
type Side = keyof typeof programs;
const sides = ["typescript", "rust"] as const;

describe.skipIf(!binary)("a self-hosted library", () => {
  let root: string;
  const running = new Set<ReturnType<typeof serve>>();
  // Not made yet: a first run makes it.
  const directory = (side: Side) => join(root, side, "library");

  function serve(side: Side, ...flags: string[]) {
    const [program, ...first] = programs[side];
    const renderer = ["--renderer-directory", join(root, "renderer")];
    const child = spawn(program!, [...first, ...renderer, ...flags]);
    const said = { out: "", err: "" };
    child.stdout.on("data", (text) => (said.out += text));
    child.stderr.on("data", (text) => (said.err += text));
    const ended = new Promise<number | null>((done) => child.once("close", done));
    const program_ = {
      said,
      ended,
      async stop() {
        child.kill();
        running.delete(program_);
        return ended;
      },
      /** The link it prints, once it answers. */
      async link() {
        await until(() => said.out.includes("#pair=") || child.exitCode !== null);
        const url = /http\S+/.exec(said.out)?.[0];
        if (!url) throw new Error(`it printed no link: ${said.err}`);
        return url;
      },
    };
    running.add(program_);
    return program_;
  }
  const inLibrary = (side: Side, ...flags: string[]) =>
    serve(side, "--library-directory", directory(side), ...flags);

  const signIn = async (at: string, link: string, headers = {}) => {
    const token = new URL(link).hash.slice("#pair=".length);
    const answer = await ask(
      at,
      "/api/pair",
      { Origin: at, ...headers },
      { method: "POST", body: JSON.stringify({ token }) },
    );
    return { status: answer.status, cookie: String(answer.headers["set-cookie"]).split(";")[0]! };
  };
  const session = async (at: string, cookie: string) =>
    (await ask(at, "/api/session", { Cookie: cookie })).status;

  beforeAll(async () => {
    root = await mkdtemp(join(tmpdir(), "inkling-serve-"));
    mkdirSync(join(root, "renderer"));
    writeFileSync(join(root, "renderer", "index.html"), "<!doctype html>");
  });
  afterAll(async () => {
    await Promise.all([...running].map((program) => program.stop()));
    await clearAway(root);
  });

  test("the link, the sign-in and the address last through a restart until a new link", async () => {
    const seen = await Promise.all(
      sides.map(async (side) => {
        const first = inLibrary(side);
        const link = await first.link();
        const at = new URL(link).origin;
        expect((await ask(at, "/")).body).toBe("<!doctype html>");
        const { status, cookie } = await signIn(at, link);
        expect(status).toBe(204);
        const code = await first.stop();
        const log = readFileSync(join(directory(side), "logs/inkling.log"), "utf8");
        // The terminal shows the log too, and only the terminal shows the link.
        expect(first.said.err).toContain("  web access opened  port=");
        expect(log).toContain("  inkling started  ");
        if (process.platform !== "win32") expect(log).toContain("  inkling closed  code=0");
        expect(log + first.said.err).not.toContain(new URL(link).hash.slice(6));

        const again = inLibrary(side);
        expect(await again.link()).toBe(link);
        expect(await session(at, cookie)).toBe(204);
        await again.stop();
        const renewed = inLibrary(side, "--new-link");
        const newLink = await renewed.link();
        expect(newLink).not.toBe(link);
        expect(new URL(newLink).origin).toBe(at);
        expect(await session(at, cookie)).toBe(401);
        await until(() => renewed.said.out.includes("signed out"));
        await renewed.stop();
        const words = (text: string, of: string) =>
          text.replaceAll(directory(side), "<library>").replaceAll(of, "<link>");
        return {
          code: process.platform === "win32" ? 0 : code,
          first: words(first.said.out, link),
          renewed: words(renewed.said.out, newLink),
        };
      }),
    );
    expect(seen[1]).toEqual(seen[0]!);
  }, 60_000);

  test("a given port is used or the server fails, and the link shows the public address", async () => {
    const taken = createServer();
    await new Promise<void>((listening) => taken.listen(0, "127.0.0.1", listening));
    const { port } = taken.address() as AddressInfo;
    for (const side of sides) {
      const refused = inLibrary(side, "--port", String(port));
      expect(await refused.ended).toBe(1);
      expect(refused.said.out).toBe("");
      expect(refused.said.err).toContain("inkling could not open web access: ");
    }
    await new Promise((closed) => taken.close(closed));
    for (const side of sides) {
      const flags = [`--port=${port}`, "--host", "0.0.0.0"];
      const local = inLibrary(side, ...flags);
      expect(new URL(await local.link()).origin).toBe(`http://127.0.0.1:${port}`);
      await local.stop();
      const proxied = inLibrary(side, ...flags, "--public-url", "https://desk.example.net/inkling");
      const link = await proxied.link();
      expect(new URL(link).origin).toBe("https://desk.example.net");
      const forwarded = {
        Origin: "https://desk.example.net",
        "X-Forwarded-Host": "desk.example.net",
        "X-Forwarded-Proto": "https",
      };
      expect((await signIn(`http://127.0.0.1:${port}`, link, forwarded)).status).toBe(204);
      await proxied.stop();
    }
  }, 60_000);

  test("wrong flags are refused before a library is made", async () => {
    const wrong = [
      ["--port", "65536"],
      ["--port", "+80"],
      ["--public-url", "ftp://desk.example.net"],
      ["--renderer-directory", root],
      ["--nothing", "x"],
      ["--new-link=yes"],
    ];
    await Promise.all(
      sides.flatMap((side) =>
        wrong.map(async (flags) => {
          const at = join(root, "never", side);
          const refused = serve(side, "--library-directory", at, ...flags);
          expect({ side, flags, code: await refused.ended }).toEqual({ side, flags, code: 1 });
          expect(refused.said.err).not.toBe("");
          expect(existsSync(at)).toBe(false);
        }),
      ),
    );
  }, 60_000);

  test("no app takes a Rust one over, and a second one is refused", async () => {
    const first = inLibrary("rust");
    await first.link();
    const { client, close } = await open(directory("rust"));
    expect((await client.webAccess({})).url).toBe(await first.link());
    await close();
    await expect(dial(directory("rust"), "host")).rejects.toBeInstanceOf(LibraryServedElsewhere);
    const second = inLibrary("rust");
    expect(await second.ended).toBe(1);
    expect(second.said.err).toContain("another inkling has this library open");
    await first.stop();
  }, 60_000);
});
