import { Database } from "bun:sqlite";
import { afterEach, expect, test } from "bun:test";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { LibraryRpcs } from "@inkling/contracts";
import { AgentRpcs, agentTextPage } from "@inkling/contracts/agent";
import { layerPlatform } from "@inkling/rpc-electron/client-main";
import { connect } from "@inkling/rpc-electron/promise-client";
import { layerProtocol, queuedPorts } from "@inkling/rpc-electron/server";
import { Effect, Fiber, Layer } from "effect";
import { makeLibraryServer } from "./library-server.ts";
import { MemoryPort } from "./test-memory-port.ts";

const closers: (() => Promise<unknown>)[] = [];
afterEach(async () => {
  for (const close of closers.splice(0).reverse()) await close();
});

/** A library server with the app's connection and an AI tool's, as the service holds them. */
async function library() {
  const root = await mkdtemp(join(tmpdir(), "inkling-agent-"));
  closers.push(() => rm(root, { recursive: true, force: true }));
  const rendererDirectory = join(root, "renderer");
  await mkdir(rendererDirectory, { recursive: true });
  await writeFile(join(rendererDirectory, "index.html"), "<!doctype html>");
  const apps = queuedPorts();
  const agents = queuedPorts();
  const { server } = await makeLibraryServer({
    libraryDirectory: root,
    appVersion: "0.0.0-test",
    rendererDirectory,
    workerPorts: queuedPorts().source,
    desktopProtocol: layerProtocol(apps.source),
    agentProtocol: layerProtocol(agents.source),
  });
  const launched: Effect.Effect<never, unknown> = Layer.launch(server);
  const fiber = Effect.runFork(launched);
  closers.push(() => Effect.runPromise(Fiber.interrupt(fiber)));
  const port = (ports: typeof apps) => {
    const [serverPort, clientPort] = MemoryPort.pair();
    ports.offer(serverPort);
    closers.push(async () => {
      serverPort.close();
      clientPort.close();
    });
    return clientPort;
  };
  const app = await connect(LibraryRpcs, layerPlatform(port(apps)));
  const agent = await connect(AgentRpcs, layerPlatform(port(agents)));
  closers.push(app.close, agent.close);
  return { root, app: app.client, agent: agent.client, agentPort: () => port(agents) };
}

const allow = { read: true, save: true };
const reasonOf = (request: Promise<unknown>) =>
  request.then(
    () => "answered",
    (error: { reason?: string }) => error.reason,
  );

test("reading and saving are each off until turned on, and the library enforces both", async () => {
  const { root, app, agent } = await library();
  const read = () => reasonOf(agent.agentList({}));
  const save = () => reasonOf(agent.agentSaveNote({ text: "kept" }));
  expect([await read(), await save()]).toEqual(["read-off", "save-off"]);

  await app.setAgentAccess({ read: true, save: false });
  expect([await read(), await save()]).toEqual(["answered", "save-off"]);
  await app.setAgentAccess({ read: false, save: true });
  expect([await read(), await save()]).toEqual(["read-off", "answered"]);

  expect(await app.agentAccess({})).toEqual({ read: false, save: true });
  expect(JSON.parse(await readFile(join(root, "agent-access.json"), "utf8"))).toEqual({
    read: false,
    save: true,
  });
});

test("an AI tool's connection cannot make the app's calls", async () => {
  const { app, agentPort } = await library();
  const { id } = await app.createNote({ body: "mine" });
  const intruder = await connect(LibraryRpcs, layerPlatform(agentPort()));
  closers.push(intruder.close);
  await expect(intruder.client.deleteItem({ id })).rejects.toBeDefined();
  await expect(intruder.client.setAgentAccess(allow)).rejects.toBeDefined();
  expect(await app.item({ id })).not.toBeNull();
  expect(await app.agentAccess({})).toEqual({ read: false, save: false });
});

test("reads narrow by kind and Space, page newest first, and leave the Trash out", async () => {
  const { app, agent } = await library();
  await app.setAgentAccess(allow);
  const note = await agent.agentSaveNote({ text: "a heron by the canal", title: "Heron" });
  const quote = await agent.agentSaveQuote({
    text: "A heron waits.",
    attribution: "Someone",
  });
  const trashed = await agent.agentSaveNote({ text: "a heron thrown away" });
  await app.setArchived({ id: trashed.id, archived: true });
  const picked = await app.createSpace({ name: "Birds", kind: "regular" });
  await app.addToSpace({ spaceId: picked.id, itemId: quote.id });
  const smart = await app.createSpace({ name: "Canals", query: { text: "canal" } });

  const ids = async (request: Promise<{ items: ReadonlyArray<{ id: string }> }>) =>
    (await request).items.map((item) => item.id);
  expect(await ids(agent.agentList({}))).toEqual([quote.id, note.id]);
  expect(await ids(agent.agentList({ kind: "Note" }))).toEqual([note.id]);
  expect(await ids(agent.agentList({ spaceId: picked.id }))).toEqual([quote.id]);
  expect(await ids(agent.agentList({ spaceId: smart.id }))).toEqual([note.id]);
  expect((await ids(agent.agentSearch({ query: "heron" }))).sort()).toEqual(
    [note.id, quote.id].sort(),
  );
  expect(await ids(agent.agentSearch({ query: "heron", spaceId: picked.id }))).toEqual([quote.id]);
  expect(await ids(agent.agentSearch({ query: "heron", kind: "Note" }))).toEqual([note.id]);
  expect(await ids(agent.agentSearch({ query: "heron", kind: "PDF" }))).toEqual([]);

  const first = await agent.agentList({ limit: 1 });
  expect(await ids(agent.agentList({ limit: 1, cursor: first.next! }))).toEqual([note.id]);

  expect(await agent.agentItem({ id: quote.id })).toMatchObject({
    kind: "Quote",
    text: "A heron waits.",
    attribution: "Someone",
    spaces: ["Birds"],
  });
  expect(await reasonOf(agent.agentItem({ id: trashed.id }))).toBe("not-found");
  expect(await agent.agentSpaces({})).toEqual([
    { id: picked.id, name: "Birds", smart: false, itemCount: 1 },
    { id: smart.id, name: "Canals", smart: true, itemCount: null },
  ]);
});

test("a search by color picks its matches from inside the Space", async () => {
  const { root, app, agent } = await library();
  await app.setAgentAccess(allow);
  const inside = await agent.agentSaveNote({ text: "one" });
  const outside = await agent.agentSaveNote({ text: "two" });
  const picked = await app.createSpace({ name: "Picked", kind: "regular" });
  await app.addToSpace({ spaceId: picked.id, itemId: inside.id });
  // As the palette job would have it, the item outside the Space showing more of the color.
  const database = new Database(join(root, "library.sqlite3"));
  // Not prepared: on Windows a statement left open keeps the file from being removed.
  const insert = "INSERT INTO item_colors (item_id, family, coverage) VALUES (?, 'red', ?)";
  database.run(insert, [inside.id, 0.2]);
  database.run(insert, [outside.id, 0.9]);
  database.close();

  const found = await agent.agentSearch({ query: "red", spaceId: picked.id, limit: 1 });
  expect(found.items.map((item) => item.id)).toEqual([inside.id]);
});

test("long text comes in parts that do not split a character", async () => {
  const { app, agent } = await library();
  await app.setAgentAccess(allow);
  const body = `${"a".repeat(agentTextPage - 1)}🪶 and the rest`;
  const { id } = await agent.agentSaveNote({ text: body });
  const first = await agent.agentItem({ id });
  const rest = await agent.agentItem({ id, textOffset: first.nextTextOffset! });
  expect(first.text).toHaveLength(agentTextPage - 1);
  expect(first.text + rest.text).toBe(body);
  expect(rest.nextTextOffset).toBeNull();
});

test("a saved file comes back as its bytes", async () => {
  const { app, agent } = await library();
  await app.setAgentAccess(allow);
  const bytes = new TextEncoder().encode("col,val\n1,2\n");
  const { id } = await agent.agentSaveFile({ fileName: "table.csv", bytes });
  const file = await agent.agentFile({ id });
  expect({ ...file, bytes: new TextDecoder().decode(file.bytes) }).toEqual({
    fileName: "table.csv",
    mimeType: "application/octet-stream",
    bytes: "col,val\n1,2\n",
  });
});

test("a link cannot make inkling reach the user's own network, and saves are limited", async () => {
  const { app, agent } = await library();
  await app.setAgentAccess(allow);
  for (const url of [
    "http://127.0.0.1:8080/",
    "http://router/",
    "http://169.254.169.254/latest",
    "file:///etc/passwd",
    "example.com",
  ])
    expect(await reasonOf(agent.agentSaveLink({ url }))).toBe("failed");
  expect((await agent.agentList({})).items).toEqual([]);

  const reasons = [];
  for (let index = 0; index < 30; index++)
    reasons.push(await reasonOf(agent.agentSaveNote({ text: `note ${index}` })));
  expect(reasons.at(-1)).toBe("busy");
});
