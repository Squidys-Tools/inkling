// Holds what the Rust service takes in from outside the app, and what it asks of the app, to the
// TypeScript service's. Needs the Rust binary, as `services.ts` says.

import type { Peer } from "@inkling/rpc-electron/peer";
import { createPeer } from "@inkling/rpc-electron/peer";
import { fixture } from "@inkling/jobs/test-fixtures";
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import type { ChildProcess } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  symlinkSync,
  utimesSync,
  writeFileSync,
} from "node:fs";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createIntake } from "../../apps/desktop/src/service/intake.ts";
import { serviceAddress } from "../../apps/desktop/src/service/address.ts";
import type { AppCalls, Handlers, ServiceCalls } from "../../apps/desktop/src/service/protocol.ts";
import { ask, binary, dial, open, serveTypeScript, startRustIn, step } from "./services.ts";

/** An app that answers what it is asked, and remembers it. */
function madeUpApp() {
  const asked: { name: string; input: unknown }[] = [];
  const answers = { pairing: Promise.resolve(true), hasWindow: true };
  const note =
    <Input, Output>(name: string, answer: (input: Input) => Output) =>
    (input?: Input) => {
      asked.push({ name, input });
      return answer(input as Input);
    };
  const logged: string[] = [];
  const handlers: Handlers<AppCalls> = {
    runAction: note("runAction", ({ command }: { command?: string }) =>
      command === "nonsense" || !command ? null : answers.hasWindow,
    ),
    windowState: note("windowState", () =>
      answers.hasWindow ? ({ path: "/library" } as never) : null,
    ),
    windowScreenshot: note("windowScreenshot", () =>
      answers.hasWindow ? Buffer.from("a png").toString("base64") : null,
    ),
    approvePairing: note("approvePairing", () => answers.pairing),
    cancelPairing: note("cancelPairing", () => {}),
    shellThumbnail: note("shellThumbnail", () => null),
    // Failures from before the app connected come together, so each is remembered by itself.
    captureFailed: (failures) =>
      void failures.forEach((failure) => asked.push({ name: "captureFailed", input: failure })),
    openItem: note("openItem", () => {}),
    log: ({ record }) => void logged.push(record.event),
    cannotOpen: note("cannotOpen", () => {}),
    quit: note("quit", () => {}),
  };
  return { handlers, asked, answers, logged };
}

type Service = Pick<Peer<ServiceCalls>, "call">;
type Client = Awaited<ReturnType<typeof open>>["client"];
type Side = {
  directory: string;
  client: Client;
  service: Service;
  app: ReturnType<typeof madeUpApp>;
};

const until = async (is: () => boolean | Promise<boolean>) => {
  while (!(await is())) await new Promise((later) => setTimeout(later, 20));
};

describe.skipIf(!binary)("the Rust service's captures", () => {
  let root: string;
  let shots: string;
  let sides: [Side, Side];
  let child: ChildProcess;
  const ending: (() => unknown)[] = [];

  const both = async <T>(act: (side: Side) => Promise<T>) => {
    const [expected, answered] = await Promise.all(sides.map(act));
    return { expected: expected!, answered: answered! };
  };
  /** The same on both, with each library's own ids and paths left out. */
  const same = async (act: (side: Side) => Promise<unknown>) => {
    const { expected, answered } = await both(async (side) => {
      const text = JSON.stringify((await act(side)) ?? null);
      return JSON.parse(text.replace(/[0-9a-f]{8}-[0-9a-f-]{27}/gu, "id")) as unknown;
    });
    expect(answered).toEqual(expected);
    return answered;
  };
  const cards = async ({ client }: Side) => {
    const page = await client.cards({ scope: { _tag: "Active" }, cursor: null, limit: 100 });
    return page.cards
      .map(({ kind, title, sourceUrl, description }) => ({ kind, title, sourceUrl, description }))
      .sort((a, b) => JSON.stringify(a).localeCompare(JSON.stringify(b)));
  };

  beforeAll(async () => {
    root = realpathSync(await mkdtemp(join(tmpdir(), "inkling-intake-")));
    shots = join(root, "Pictures", "Screenshots");
    mkdirSync(shots, { recursive: true });
    const [typescript, rust] = [join(root, "typescript"), join(root, "rust")];
    for (const directory of [typescript, rust]) mkdirSync(directory);
    const fixtures = resolve("packages/contracts/fixtures/inbox");
    for (const directory of [typescript, rust]) {
      mkdirSync(join(directory, "inbox"));
      for (const name of readdirSync(fixtures))
        copyFileSync(join(fixtures, name), join(directory, "inbox", name));
    }

    const app = madeUpApp();
    ending.push(await step("TypeScript", serveTypeScript(typescript)));
    const library = await step("connecting to TypeScript", open(typescript));
    ending.push(library.close);
    const peer = {
      call: async (name: keyof AppCalls, input: never) => app.handlers[name](input),
    } as unknown as Peer<AppCalls>;
    const intake = createIntake({
      libraryDirectory: typescript,
      picturesDirectory: join(root, "Pictures"),
      library: async () => library.client,
      app: () => peer,
      openApp: async () => peer,
    });
    await intake.start();
    ending.push(intake.stop);
    const service = {
      call: async (name: keyof typeof intake.calls, input: never) => intake.calls[name](input),
    } as unknown as Service;

    child = startRustIn(rust, "--pictures-directory", join(root, "Pictures"));
    const rustApp = madeUpApp();
    const { port } = await step("connecting to Rust", dial(rust, "host"));
    const rustLibrary = await open(rust);
    ending.push(rustLibrary.close);
    sides = [
      { directory: typescript, client: library.client, service, app },
      {
        directory: rust,
        client: rustLibrary.client,
        service: createPeer<AppCalls>(port, rustApp.handlers) as unknown as Service,
        app: rustApp,
      },
    ];
  }, 60_000);

  afterAll(async () => {
    for (const end of ending.reverse()) await end();
    if (child && child.exitCode === null) {
      const gone = new Promise((exited) => child.once("exit", exited));
      child.kill();
      await gone;
    }
    await rm(root, { recursive: true, force: true });
  });

  test("the inbox is taken in at the start, and what cannot be is set aside", async () => {
    const left = ({ directory }: Side) => ({
      inbox: readdirSync(join(directory, "inbox")).sort(),
      rejected: readdirSync(join(directory, "inbox", "rejected")).sort(),
    });
    await same(async (side) => {
      await side.service.call("importInbox");
      await side.service.call("inboxIdle");
      return { ...left(side), cards: await cards(side), asked: side.app.asked.splice(0) };
    });

    // Written again, with more that is wrong, and one that this library has already.
    const intent = (payload: unknown, more = {}) =>
      JSON.stringify({
        version: 1,
        receivedAt: "2026-01-02T03:04:05.000Z",
        source: " a tool ",
        payload,
        ...more,
      });
    const note = { version: 1, kind: "note", text: "a new note" };
    const files = [
      intent(note),
      `\uFEFF${intent({ ...note, text: "after a byte order mark" })}`,
      intent({ ...note, text: "a day" }, { receivedAt: "2026-01-02" }),
      intent({ ...note, text: "never" }, { receivedAt: "yesterday" }),
      intent({ ...note, text: "of a later kind" }, { version: 2 }),
      intent({ ...note, text: "from nobody" }, { source: "  " }),
      intent({ ...note, version: 2 }),
      intent({ ...note, text: " " }),
      intent({ version: 1, kind: "page", url: "ftp://example.com" }),
      intent({ version: 1, kind: "page", url: "https://example.com/articles/inbox-page" }),
      JSON.stringify([]),
      "",
      Buffer.from([0x7b, 0xff, 0x7d]),
    ];
    const names = files.map((text) => `${createHash("sha256").update(text).digest("hex")}.json`);
    const old = `${"0".repeat(64)}.json`;
    for (const { directory } of sides) {
      files.forEach((text, index) => writeFileSync(join(directory, "inbox", names[index]!), text));
      mkdirSync(join(directory, "inbox", `${"1".repeat(64)}.json`));
      if (process.platform !== "win32")
        symlinkSync(
          join(directory, "library.sqlite3"),
          join(directory, "inbox", `${"2".repeat(64)}.json`),
        );
      writeFileSync(join(directory, "inbox", "rejected", old), "");
      const longAgo = Date.now() / 1_000 - 31 * 24 * 60 * 60;
      utimesSync(join(directory, "inbox", "rejected", old), longAgo, longAgo);
    }
    const found = await same(async (side) => {
      await side.service.call("importInbox");
      await side.service.call("inboxIdle");
      return { ...left(side), cards: await cards(side), asked: side.app.asked.splice(0) };
    });
    expect(JSON.stringify(found)).toContain("after a byte order mark");
    expect(JSON.stringify(found)).toContain("openItem");
    expect(JSON.stringify(found)).not.toContain(old);
  }, 30_000);

  test("the browser extension's port answers alike", async () => {
    const reach = await Promise.all(
      sides.map(async ({ directory, service }) => {
        const { running, port } = await service.call("captureReceiver");
        expect(running).toBe(true);
        const token = readFileSync(join(directory, "pairing_token"), "utf8");
        return { origin: `http://127.0.0.1:${port}`, token };
      }),
    );
    let limited = 0;
    const request = async (
      path: string,
      headers: Record<string, string | undefined>,
      more: { method?: string; body?: string } = {},
    ) => {
      // The port takes 60 of these in a minute, and a new token does not start it over.
      const answer = await same(async (side) => {
        const { origin, token } = reach[sides.indexOf(side)]!;
        const sent = Object.fromEntries(
          Object.entries({ Authorization: `Bearer ${token}`, ...headers }).filter(
            (entry): entry is [string, string] => entry[1] !== undefined,
          ),
        );
        const answered = await ask(origin, path, sent, more);
        if (answered.body === "") {
          delete answered.headers["content-length"];
          delete answered.headers["transfer-encoding"];
        }
        return answered;
      });
      return answer as Awaited<ReturnType<typeof ask>>;
    };
    const json = { "Content-Type": "application/json; charset=utf-8" };
    const extension = { Origin: "chrome-extension://abcdefghijklmnop" };
    const post = (path: string, body: unknown, headers = {}) => {
      const text = typeof body === "string" ? body : JSON.stringify(body);
      const length = { "Content-Length": String(Buffer.byteLength(text)) };
      return request(path, { ...json, ...length, ...headers }, { method: "POST", body: text });
    };
    const save = (body: unknown) => {
      limited += 1;
      return post("/v1/captures", body, extension);
    };

    // Who may ask at all.
    for (const headers of [
      { Host: "evil.example" },
      { Origin: "https://evil.example" },
      { Origin: "chrome-extension://" },
      { Origin: "chrome-extension://a/b" },
      { Origin: "null", Authorization: undefined },
      { Authorization: undefined },
      { Authorization: "Bearer " },
      { Authorization: "Basic abc" },
    ])
      expect((await request("/v1/health", headers)).status).toBeGreaterThan(400);
    for (const headers of [{}, extension, { Origin: "app://local" }, { Origin: "null" }]) {
      limited += 1;
      expect((await request("/v1/health?a=1", headers)).status).toBe(200);
    }
    await request("/v1/captures", extension, { method: "OPTIONS" });
    await request("/v1/captures", { Origin: "https://evil.example" }, { method: "OPTIONS" });
    for (const [path, method] of [
      ["/", "GET"],
      ["/v1/captures", "GET"],
      ["/v1/health", "POST"],
    ]) {
      limited += 1;
      expect((await request(path!, {}, { method })).status).toBe(404);
    }

    // What can be saved.
    const url = "https://example.com/page?b=1#part";
    const v1 = { version: 1 };
    for (const [body, status] of [
      [{ ...v1, kind: "page", url, title: ` ${"é".repeat(499)}😀 end ` }, 201],
      [{ ...v1, kind: "page", url }, 201],
      [{ ...v1, kind: "note", text: "  from the browser\n" }, 201],
      [{ ...v1, kind: "quote", url, selection: `${"q".repeat(1_499)}😀`, attribution: " " }, 201],
      [
        { ...v1, kind: "quote", url: "http://www.example.org", selection: "s", attribution: "By" },
        201,
      ],
      [{ ...v1, kind: "image", url, imageUrl: "https://nothing.invalid/a.png" }, 201],
      [{ ...v1, kind: "page", url: "https://me@example.com" }, 422],
      [{ ...v1, kind: "page", url: "file:///etc/passwd" }, 422],
      [{ ...v1, kind: "page", url: "nowhere" }, 422],
      [{ ...v1, kind: "page", url: "" }, 422],
      [{ ...v1, kind: "page", url, title: null }, 422],
      [{ ...v1, kind: "page", url, author: "a".repeat(241) }, 422],
      [{ ...v1, kind: "page", url, publishedDate: "a".repeat(65) }, 422],
      [{ ...v1, kind: "page", url, defuddledHtml: "a".repeat(2 * 1024 * 1024 + 1) }, 422],
      [{ ...v1, kind: "page", url, imageUrls: [1] }, 422],
      [{ ...v1, kind: "video", url }, 422],
      [{ version: 2, kind: "note", text: "a" }, 422],
      [{ version: 1.5, kind: "note", text: "a" }, 422],
      ['{"version":1,"kind":"note","text":"\\ud800"}', 422],
      ["[]", 422],
      ["{", 422],
      ...[
        "http://127.0.0.1/a",
        "http://0x7f.1/a",
        "http://[::1]/a",
        "http://[::ffff:10.0.0.1]/a",
        "http://[fd00::1]/a",
        "http://[2001:db8::1]/a",
        "http://100.64.0.1/a",
        "http://router/a",
        "http://nas.local./a",
        "http://user:pass@example.com/a",
        "example.com/a.png",
      ].map((imageUrl) => [{ ...v1, kind: "image", url, imageUrl }, 422] as const),
    ] as const)
      expect({ body, status: (await save(body)).status }).toEqual({ body, status });
    limited += 3;
    expect((await post("/v1/captures", "", extension)).status).toBe(413);
    expect((await post("/v1/captures", "{}", { "Content-Type": "text/plain" })).status).toBe(415);
    const large = { "Content-Length": String(5 * 1024 * 1024 + 1) };
    expect((await request("/v1/captures", { ...json, ...large }, { method: "POST" })).status).toBe(
      413,
    );
    await same(cards);
    // The one it had already is shown instead.
    await same(async ({ app }) => app.asked.splice(0));

    // Driving the window, which only local programs do.
    const command = { command: "openSettings" };
    expect((await post("/v1/commands", command, extension)).status).toBe(403);
    expect((await post("/v1/commands", command)).status).toBe(202);
    expect((await post("/v1/commands", { command: "nonsense" })).status).toBe(422);
    expect((await post("/v1/commands", "{")).status).toBe(422);
    expect((await request("/v1/state", {})).body).toBe('{"path":"/library"}');
    expect((await request("/v1/screenshot", {})).body).toBe("a png");
    expect((await request("/v1/commands", {})).status).toBe(404);
    for (const { app } of sides) app.answers.hasWindow = false;
    expect((await post("/v1/commands", command)).status).toBe(409);
    for (const path of ["/v1/state", "/v1/screenshot"])
      expect((await request(path, {})).status).toBe(409);
    for (const { app } of sides) app.asked.splice(0);

    // The extension's own problems, for the log.
    const failure = { at: Date.now() - 5_000, reason: "lost", status: 500 };
    limited += 3;
    expect((await post("/v1/extension-failures", { failures: [failure, null] })).status).toBe(204);
    expect((await post("/v1/extension-failures", { failures: 1 })).status).toBe(422);
    expect((await post("/v1/extension-failures", "{")).status).toBe(422);

    // Connecting an extension: the user is asked, and the answer is read once.
    const pair = async () => {
      limited += 1;
      const started = await both(async (side) => {
        const { origin } = reach[sides.indexOf(side)]!;
        const answer = await ask(origin, "/v1/pair", extension, { method: "POST" });
        return { status: answer.status, ...(JSON.parse(answer.body) as { id?: string }) };
      });
      expect(started.answered.status).toBe(started.expected.status);
      const ids = [started.expected.id, started.answered.id];
      const read = async (side: Side) => {
        const at = sides.indexOf(side);
        const { origin, token } = reach[at]!;
        const answer = await ask(origin, `/v1/pair/${ids[at]}`, extension);
        return { status: answer.status, body: answer.body.replace(token, "token") };
      };
      return {
        status: started.answered.status,
        read: () => same(read),
        /** The answer once there is one, which each service has in its own time. */
        decided: () =>
          same(async (side) => {
            let answer = await read(side);
            await until(async () => {
              if (!answer.body.includes("pending")) return true;
              answer = await read(side);
              return false;
            });
            return answer;
          }),
      };
    };
    expect((await request("/v1/pair", {}, { method: "POST" })).status).toBe(403);
    expect((await request("/v1/pair/unknown", extension)).status).toBe(404);
    const approved = await pair();
    expect(approved.status).toBe(202);
    expect(await approved.decided()).toMatchObject({
      body: '{"status":"approved","token":"token"}',
    });
    expect(await approved.read()).toMatchObject({ status: 404 });
    for (const { app } of sides) app.answers.pairing = new Promise(() => {});
    const waiting = await pair();
    expect(await waiting.read()).toMatchObject({ body: '{"status":"pending"}' });
    // Another asks while the user decides: neither gets it.
    expect((await pair()).status).toBe(409);
    expect(await waiting.read()).toMatchObject({ body: '{"status":"denied"}' });
    await until(() => sides.every(({ app }) => app.asked.length === 3));
    await same(async ({ app }) => app.asked.splice(0));

    // A new token, and the old one stops working.
    expect(await same(({ service }) => service.call("testReceiver"))).toBe(true);
    limited += 1;
    await same(({ service }) => service.call("regeneratePairingToken"));
    expect((await request("/v1/health", {})).status).toBe(401);
    for (const [index, { directory }] of sides.entries())
      reach[index]!.token = readFileSync(join(directory, "pairing_token"), "utf8");
    expect(limited).toBeLessThan(60);
    while (limited++ < 60) expect((await request("/v1/health", {})).status).toBe(200);
    expect((await request("/v1/health", {})).status).toBe(429);
    expect(await same(({ service }) => service.call("testReceiver"))).toBe(false);
  }, 60_000);

  test("screenshots are taken in from the same folders, and remembered alike", async () => {
    const saved = ({ directory }: Side) => {
      const path = join(directory, "screenshot-import.json");
      return existsSync(path) ? (JSON.parse(readFileSync(path, "utf8")) as unknown) : null;
    };
    const state = () => same(({ service }) => service.call("screenshotState"));
    const configure = (change: Parameters<ServiceCalls["configureScreenshots"]>[0]) =>
      same(({ service }) =>
        service.call("configureScreenshots", change).catch((error: Error) => {
          // The system's own words for a missing file differ.
          const missing = /^(?:ENOENT|No such file|The system cannot find the file).*/u;
          return { refused: error.message.replace(missing, "missing") };
        }),
      );
    const bothSay = async (is: (state: string) => boolean) => {
      await until(async () => {
        const states = await Promise.all(sides.map((side) => side.service.call("screenshotState")));
        return states.every((one) => is(JSON.stringify(one)));
      });
      return state();
    };
    const settled = async (count: number) => {
      const now = await bothSay((said) => said.includes(`"imported":${count},`));
      await same(async (side) => saved(side));
      return now;
    };
    const picture = (folder: string, name: string, from: string) => {
      const bytes = fixture(from);
      writeFileSync(join(folder, name), bytes);
      return bytes;
    };

    expect(await state()).toMatchObject({ enabled: false, folders: [{ directory: shots }] });
    picture(shots, "Here before.png", "image-meme-01.png");
    // A time that has a fraction, as the systems keep it.
    utimesSync(join(shots, "Here before.png"), 1_700_000_000.123_456, 1_700_000_000.123_456);
    writeFileSync(join(shots, "notes.txt"), "not a picture");
    expect(await configure({ enabled: true })).toMatchObject({ status: "watching", imported: 0 });
    await same(async (side) => saved(side));

    picture(shots, "Screenshot 2026-11-15 at 9.41.07.PNG", "image-rotated-01.png");
    writeFileSync(join(shots, ".hidden.png"), "hidden");
    writeFileSync(join(shots, "empty.png"), "");
    expect(await settled(1)).toMatchObject({ status: "watching" });

    // Another folder, added while on, and one that is not there.
    const more = join(root, "more");
    mkdirSync(more);
    picture(more, "old.png", "image-meme-01.png");
    expect(await configure({ add: more })).toMatchObject({ enabled: true });
    expect(await configure({ add: join(root, "nowhere") })).toEqual({ refused: "missing" });
    // The same picture under another name is the one already here.
    picture(more, "copy.png", "image-rotated-01.png");
    writeFileSync(join(more, "broken.png"), "not an image at all");
    await bothSay((said) => said.includes("Couldn’t read or save"));
    rmSync(join(more, "broken.png"));
    await bothSay((said) => !said.includes("Couldn’t read or save"));
    await settled(1);

    rmSync(more, { recursive: true });
    await bothSay((said) => said.includes("missing-folder"));
    expect(await configure({ remove: more })).toMatchObject({ status: "watching" });
    expect(await configure({ remove: shots })).toHaveProperty("refused");
    expect(await configure({ enabled: false })).toMatchObject({ status: "off" });
    await same(async (side) => saved(side));
    rmSync(shots, { recursive: true });
    expect(await configure({ enabled: true })).toEqual({ refused: "missing" });
    expect(await state()).toMatchObject({ enabled: false, status: "error" });
    await same(cards);
  }, 60_000);

  test("an image is saved without a worker, and one that is none keeps its page", async () => {
    const [, rust] = sides;
    const token = readFileSync(join(rust.directory, "pairing_token"), "utf8");
    // The other tests used up this service's minute, so the inbox takes these.
    expect(token).toMatch(/^[0-9a-f]{64}$/u);
    const before = (await cards(rust)).length;
    for (const [name, imageUrl] of [
      ["8", "https://example.com/photo.png"],
      ["9", "https://example.com/nothing.png"],
    ])
      writeFileSync(
        join(rust.directory, "inbox", `${name!.repeat(64)}.json`),
        JSON.stringify({
          version: 1,
          receivedAt: "2026-01-02T03:04:05Z",
          source: "test",
          payload: { version: 1, kind: "image", url: `https://example.com/${name}`, imageUrl },
        }),
      );
    await rust.service.call("importInbox");
    await rust.service.call("inboxIdle");
    const after = await cards(rust);
    expect(after).toHaveLength(before + 2);
    expect(after.map(({ title }) => title)).toContain("photo.png");
    expect(after.map(({ sourceUrl }) => sourceUrl)).toContain("https://example.com/9");
  }, 20_000);

  test("it stops when the app asks, and leaves nothing behind", async () => {
    const [, rust] = sides;
    await expect(rust.service.call("nothing" as "stop")).rejects.toThrow("no call named nothing");
    const gone = new Promise((exited) => child.once("exit", exited));
    await rust.service.call("stop").catch(() => {});
    expect(await gone).toBe(0);
    expect(rust.app.logged.at(-1)).toBe("library process closed");
    if (process.platform !== "win32")
      expect(existsSync(serviceAddress(rust.directory))).toBe(false);
    expect(readdirSync(rust.directory).filter((name) => name.endsWith("-wal"))).toEqual([]);
  }, 15_000);
});

test.skipIf(!binary)(
  "a library that cannot be opened is left alone, and the app is told why",
  async () => {
    const directory = realpathSync(await mkdtemp(join(tmpdir(), "inkling-refused-")));
    const path = join(directory, "library.sqlite3");
    writeFileSync(path, "this is not a database");
    const service = startRustIn(directory, "--app", process.execPath);
    try {
      const app = madeUpApp();
      const { port } = await dial(directory, "host");
      const peer = createPeer<ServiceCalls>(port, app.handlers);
      await until(() => app.asked.length > 0);
      expect(app.asked[0]!.name).toBe("cannotOpen");
      expect(readFileSync(path, "utf8")).toBe("this is not a database");
      await expect(peer.call("screenshotState")).rejects.toThrow("not open");
      const gone = new Promise((exited) => service.once("exit", exited));
      await peer.call("stop").catch(() => {});
      expect(await gone).toBe(0);
    } finally {
      if (service.exitCode === null) service.kill();
      await rm(directory, { recursive: true, force: true });
    }
  },
  20_000,
);
