// Holds what the Rust service answers an AI tool and the `inkling` command to the TypeScript
// one's answers. Needs the Rust binary: set INKLING_RUST_LIBRARY to it.

import { LibraryRpcs } from "@inkling/contracts";
import { AgentRpcs, agentTextPage } from "@inkling/contracts/agent";
import { layerPlatform } from "@inkling/rpc-electron/client-main";
import { connect } from "@inkling/rpc-electron/promise-client";
import { fixture } from "@inkling/jobs/test-fixtures";
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import type { ChildProcess } from "node:child_process";
import { cp, mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { seedLibrary } from "../dev/seeded-library.ts";
import { binary, dial, open, openAgent, serveTypeScript, startRustIn, step } from "./services.ts";

type App = Awaited<ReturnType<typeof open>>["client"];
type Agent = Awaited<ReturnType<typeof openAgent>>["client"];

describe.skipIf(!binary)("the Rust library service for AI tools", () => {
  let root: string;
  let child: ChildProcess;
  let stopTypeScript: () => Promise<void>;
  let sides: { directory: string; app: App; agent: Agent; close: () => Promise<unknown> }[] = [];

  type Told<T> = { answer?: T; refused?: { reason: string; message: string } };
  type Side = (typeof sides)[number];
  /** Asks both, and gives what they agree on. */
  const same = async <T>(what: string, ask: (side: Side) => Promise<T>): Promise<Told<T>> => {
    const [expected, answered] = await Promise.all(
      sides.map((side) =>
        ask(side).then(
          (answer): Told<T> => ({ answer }),
          ({ _tag, reason, message }: { _tag: string; reason: string; message: string }) => ({
            refused: { _tag, reason, message },
          }),
        ),
      ),
    );
    expect(answered, what).toStrictEqual(expected!);
    return answered!;
  };
  const reason = async (ask: (agent: Agent) => Promise<unknown>) =>
    (await same(ask.toString(), ({ agent }) => ask(agent))).refused?.reason;

  beforeAll(async () => {
    root = await mkdtemp(join(tmpdir(), "inkling-agent-contract-"));
    const [typescript, rust] = [join(root, "typescript"), join(root, "rust")];
    await step("seeding", seedLibrary(typescript));
    await cp(typescript, rust, {
      recursive: true,
      filter: (source) => !source.endsWith(".sock"),
    });
    stopTypeScript = await step("starting TypeScript", serveTypeScript(typescript));
    child = startRustIn(rust);
    sides = await Promise.all(
      [typescript, rust].map(async (directory) => {
        const app = await step("connecting the app", open(directory));
        const agent = await step("connecting the AI tool", openAgent(directory));
        const close = () => Promise.all([app.close(), agent.close()]);
        return { directory, app: app.client, agent: agent.client, close };
      }),
    );
  }, 60_000);

  afterAll(async () => {
    for (const side of sides) await side.close();
    await stopTypeScript?.();
    if (child && child.exitCode === null && child.signalCode === null) {
      const gone = new Promise((exited) => child.once("exit", exited));
      child.kill();
      await gone;
    }
    await rm(root, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  });

  test("each switch is off until turned on, and is kept", async () => {
    await same("at first", ({ app }) => app.agentAccess({}));
    expect(await reason((agent) => agent.agentSpaces({}))).toBe("read-off");
    expect(await reason((agent) => agent.agentSaveNote({ text: "kept" }))).toBe("save-off");
    for (const { app, directory } of sides) {
      const access = { read: true, save: false };
      expect(await app.setAgentAccess(access)).toEqual(access);
      const kept = await readFile(join(directory, "agent-access.json"), "utf8");
      expect(JSON.parse(kept)).toEqual(access);
    }
    expect(await reason((agent) => agent.agentSpaces({}))).toBeUndefined();
    expect(await reason((agent) => agent.agentSaveNote({ text: "kept" }))).toBe("save-off");
    for (const { app } of sides) await app.setAgentAccess({ read: true, save: true });
  });

  test("an AI tool's connection cannot make the app's calls", async () => {
    for (const { directory, app } of sides) {
      const { port } = await dial(directory, "agent");
      const intruder = await connect(LibraryRpcs, layerPlatform(port));
      const calls = [
        () => intruder.client.setAgentAccess({ read: true, save: true }),
        () => intruder.client.cards({ scope: { _tag: "Active" }, cursor: null, limit: 1 }),
      ];
      for (const call of calls)
        expect(
          await call().then(
            () => "answered",
            () => "refused",
          ),
        ).toBe("refused");
      await intruder.close();

      // Nor an app the AI tool's, which no switch would stop there.
      const asApp = await dial(directory, "library");
      const misplaced = await connect(AgentRpcs, layerPlatform(asApp.port));
      expect(
        await misplaced.client.agentSpaces({}).then(
          () => "answered",
          () => "refused",
        ),
      ).toBe("refused");
      await misplaced.close();
      expect(await app.agentAccess({})).toEqual({ read: true, save: true });
    }
  });

  test("lists, searches and items match", async () => {
    const everything: { id: string; kind: string; savedAt: number }[] = [];
    let cursor: string | undefined;
    do {
      const page = await same(`list from ${cursor}`, ({ agent }) =>
        agent.agentList({ cursor, limit: 9 }),
      );
      everything.push(...page.answer!.items);
      cursor = page.answer!.next ?? undefined;
    } while (cursor);
    expect(everything.length).toBeGreaterThan(10);

    const spaces = (await same("spaces", ({ agent }) => agent.agentSpaces({}))).answer!;
    expect(spaces.length).toBeGreaterThan(0);
    const { savedAt } = everything[4]!;
    const filters = [
      ...[...new Set(everything.map((item) => item.kind))].map((kind) => ({
        kind: kind as "Note",
      })),
      ...spaces.map((space) => ({ spaceId: space.id })),
      { since: savedAt },
      { until: savedAt, kind: "Article" as const },
      { since: savedAt, until: savedAt },
      { spaceId: "not-there" },
    ];
    for (const filter of filters) {
      await same(`list ${JSON.stringify(filter)}`, ({ agent }) => agent.agentList(filter));
      await same(`search ${JSON.stringify(filter)}`, ({ agent }) =>
        agent.agentSearch({ query: "the", ...filter }),
      );
    }
    for (const limit of [0, -3, 1.5, 1000])
      await same(`limit ${limit}`, ({ agent }) => agent.agentList({ limit }));
    for (const query of ["", "  ", "red", "coffee", "nothingatall"])
      await same(`search ${query}`, ({ agent }) => agent.agentSearch({ query, limit: 5 }));
    for (const { id } of everything)
      await same(`item ${id}`, ({ agent }) => agent.agentItem({ id }));
    for (const { id } of everything.slice(0, 12)) {
      await same(`image ${id}`, ({ agent }) => agent.agentImage({ id }));
      await same(`file ${id}`, ({ agent }) => agent.agentFile({ id }));
    }
    expect(await reason((agent) => agent.agentItem({ id: "not-there" }))).toBe("not-found");
    expect(await reason((agent) => agent.agentList({ cursor: "WzFd" }))).toBe("failed");
    expect(await reason((agent) => agent.agentList({ cursor: "?" }))).toBe("failed");
  });

  test("what an AI tool saves is there for both, once", async () => {
    // Each side makes its own ids and times.
    const ids = new Map<string, string>();
    const save = async (
      name: string,
      ask: (agent: Agent) => ReturnType<Agent["agentSaveNote"]>,
    ) => {
      const saved = await same(name, async (side) => {
        const { id, ...rest } = await ask(side.agent);
        ids.set(`${side.directory} ${name}`, id);
        return rest;
      });
      return saved.answer?.status ?? saved.refused?.reason;
    };
    const about = async (name: string, textOffset?: number) =>
      (
        await same(`reading ${name}`, async ({ directory, agent }) => {
          const id = ids.get(`${directory} ${name}`)!;
          const { id: _, savedAt: _at, ...item } = await agent.agentItem({ id, textOffset });
          return item;
        })
      ).answer!;

    const link = "https://example.com/an-article?utm_source=x";
    expect(await save("link", (agent) => agent.agentSaveLink({ url: link, title: "Mine" }))).toBe(
      "created",
    );
    expect(await save("again", (agent) => agent.agentSaveLink({ url: link }))).toBe("existing");
    for (const { directory, app } of sides) {
      const id = ids.get(`${directory} link`)!;
      expect(ids.get(`${directory} again`)).toBe(id);
      expect((await app.item({ id }))!.metadata.captureSource).toBe("agent");
      await app.setArchived({ id, archived: true });
    }
    await same("in the Trash", ({ directory, agent }) =>
      agent.agentItem({ id: ids.get(`${directory} link`)! }),
    );
    expect(await save("back", (agent) => agent.agentSaveLink({ url: link }))).toBe("restored");
    for (const url of [
      "http://127.0.0.1:8080/",
      "http://router/",
      "http://169.254.169.254/latest",
      "file:///etc/passwd",
      "example.com",
    ])
      expect(await save(url, (agent) => agent.agentSaveLink({ url }))).toBe("failed");

    const quote = {
      text: " A heron waits. ",
      attribution: "Someone",
      url: "https://example.com/q",
    };
    await save("quote", (agent) => agent.agentSaveQuote(quote));
    expect(await about("quote")).toMatchObject({
      kind: "Quote",
      text: "A heron waits.",
      attribution: "Someone",
    });
    expect(await save("empty", (agent) => agent.agentSaveNote({ text: "  " }))).toBeDefined();

    // Cut between the two halves of a character.
    const body = `${"a".repeat(agentTextPage - 1)}🪶 and the rest`;
    await save("note", (agent) => agent.agentSaveNote({ text: body, title: "x".repeat(400) }));
    const first = await about("note");
    const rest = await about("note", first.nextTextOffset!);
    expect(first.text + rest.text).toBe(body);

    const files = [
      { fileName: "table.csv", bytes: new TextEncoder().encode("col,val\n1,2\n") },
      { fileName: "meme.png", bytes: new Uint8Array(await fixture("image-meme-01.png")) },
    ];
    for (const file of files) {
      expect(await save(file.fileName, (agent) => agent.agentSaveFile(file))).toBe("created");
      const { answer } = await same(`the bytes of ${file.fileName}`, ({ directory, agent }) =>
        agent.agentFile({ id: ids.get(`${directory} ${file.fileName}`)! }),
      );
      expect(answer!.bytes).toEqual(file.bytes);
    }
    expect(
      await save("the same", (agent) => agent.agentSaveFile({ ...files[1]!, fileName: "b.png" })),
    ).toBeDefined();

    let last: string | undefined;
    for (let index = 0; index < 30; index++)
      last = await save(`note ${index}`, (agent) => agent.agentSaveNote({ text: `n ${index}` }));
    expect(last).toBe("busy");
  });
});
