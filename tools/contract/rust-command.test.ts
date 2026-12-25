// The Rust `inkling` command and its MCP server, against either library service. Needs the Rust
// binaries: set INKLING_RUST_LIBRARY to the service, which the command is built beside.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import type { ChildProcess } from "node:child_process";
import { cp, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { seedLibrary } from "../dev/seeded-library.ts";
import { binary, open, serveTypeScript, startRustIn, step } from "./services.ts";

const program = join(
  dirname(binary ?? ""),
  process.platform === "win32" ? "inkling-command.exe" : "inkling-command",
);

async function run(library: string, args: string[], input = "") {
  const command = Bun.spawn([program, ...args, "--library-directory", library], {
    stdin: new Blob([input]),
    stdout: "pipe",
    stderr: "pipe",
  });
  const [out, errors, code] = await Promise.all([
    new Response(command.stdout).text(),
    new Response(command.stderr).text(),
    command.exited,
  ]);
  return { out, errors, code };
}

type Result = {
  protocolVersion?: string;
  supportedVersions?: string[];
  resultType?: string;
  tools?: { name: string; outputSchema?: object; annotations?: object }[];
  isError?: boolean;
  content?: { type: string; text: string }[];
  structuredContent?: { items: { id: string }[] };
};
type Message = { method: string; params?: object };

/** Sends `inkling mcp` its requests, closes the input, and reads all it said. */
async function mcp(library: string, requests: (Message | string)[]) {
  const lines = requests.map((request, id) =>
    typeof request === "string" ? request : JSON.stringify({ jsonrpc: "2.0", id, ...request }),
  );
  const { out, code } = await run(library, ["mcp"], `${lines.join("\n")}\n`);
  expect(code).toBe(0);
  // Every line has to be the protocol: one stray log line breaks a client.
  const answers = out
    .split("\n")
    .filter(Boolean)
    .map(
      (line) => JSON.parse(line) as { id: number | null; result: Result; error?: { code: number } },
    );
  return (id: number | null) => answers.find((answer) => answer.id === id)!;
}

const current = (version = "2026-07-28") => ({
  _meta: {
    "io.modelcontextprotocol/protocolVersion": version,
    "io.modelcontextprotocol/clientInfo": { name: "test", version: "1" },
    "io.modelcontextprotocol/clientCapabilities": {},
  },
});
const initialize = (protocolVersion: string) => ({
  method: "initialize",
  params: { protocolVersion, capabilities: {}, clientInfo: { name: "test", version: "1" } },
});
const call = (name: string, args: object, more: object = {}) => ({
  method: "tools/call",
  params: { name, arguments: args, ...more },
});
const toolNames = [
  "search_library",
  "list_items",
  "get_item",
  "get_item_image",
  "list_spaces",
  "save_to_library",
];

describe.skipIf(!binary)("the inkling command", () => {
  const missing = join(tmpdir(), "inkling-no-such-library");

  test("an option a command would drop is refused", async () => {
    const refusals: [string[], string][] = [
      [["add", "--note", "kept", "--space", "Birds"], "inkling add does not take --space."],
      [["get", "an-id", "--kind", "Note"], "does not take --kind"],
      [["add", "--quote", "words", "--title", "Mine"], "A quote takes no title."],
      [["add", "--note", "kept", "--url", "https://example.com"], "Only a quote takes"],
      [["list"], "There is no inkling library"],
    ];
    for (const [args, reason] of refusals) {
      const { code, errors, out } = await run(missing, args);
      expect([code, out]).toEqual([1, ""]);
      expect(errors).toContain(reason);
    }
  });

  test("the current MCP protocol lists every tool and answers a failed one with why", async () => {
    const answer = await mcp(missing, [
      { method: "tools/list", params: current() },
      call("list_items", {}, current()),
      // A filter there is no such thing as is refused, not ignored.
      call("list_items", { tag: "birds" }, current()),
      { method: "server/discover", params: current() },
      { method: "tools/list", params: current("2099-01-01") },
      { method: "tools/list", params: {} },
      "not json",
    ]);
    expect(answer(0).result.tools?.map((tool) => tool.name)).toEqual(toolNames);
    expect(answer(0).result.resultType).toBe("complete");
    expect(answer(1).result.isError).toBe(true);
    expect(answer(1).result.content?.[0]!.text).toContain("There is no inkling library");
    expect(answer(2).result.content?.[0]!.text).toContain("tag");
    expect(answer(3).result.supportedVersions?.[0]).toBe("2026-07-28");
    expect(answer(4).error?.code).toBe(-32022);
    expect(answer(5).error?.code).toBe(-32602);
    expect(answer(null).error?.code).toBe(-32700);
  });

  test("an AI app on an earlier MCP protocol gets only what that one has", async () => {
    const [newer, oldest, unknown] = await Promise.all(
      ["2025-11-25", "2024-11-05", "2023-01-01"].map((version) =>
        mcp(missing, [initialize(version), { method: "tools/list" }, { method: "ping" }]),
      ),
    );
    expect(newer!(0).result.protocolVersion).toBe("2025-11-25");
    expect(oldest!(0).result.protocolVersion).toBe("2024-11-05");
    expect(unknown!(0).result.protocolVersion).toBe("2025-11-25");
    expect(newer!(1).result.tools?.map((tool) => tool.name)).toEqual(toolNames);
    expect(newer!(1).result.tools?.[0]).toHaveProperty("outputSchema");
    expect(oldest!(1).result.tools?.[0]).not.toHaveProperty("outputSchema");
    expect(oldest!(1).result.tools?.[0]).not.toHaveProperty("annotations");
    expect(newer!(2).result).toEqual({});
  });

  describe("on a library", () => {
    let root: string;
    let libraries: string[];
    let stopTypeScript: () => Promise<void>;
    let child: ChildProcess;

    beforeAll(async () => {
      root = await mkdtemp(join(tmpdir(), "inkling command é "));
      libraries = [join(root, "typescript"), join(root, "rust")];
      await mkdir(libraries[0]!);
      await writeFile(join(libraries[0]!, "agent-access.json"), '{"read":true,"save":true}');
      await step("seeding", seedLibrary(libraries[0]!));
      await cp(libraries[0]!, libraries[1]!, { recursive: true });
      stopTypeScript = await step("starting TypeScript", serveTypeScript(libraries[0]!));
      child = startRustIn(libraries[1]!);
      for (const library of libraries) {
        const app = await step("connecting", open(library));
        await app.close();
      }
    }, 60_000);

    afterAll(async () => {
      await stopTypeScript?.();
      if (child && child.exitCode === null && child.signalCode === null) {
        const gone = new Promise((exited) => child.once("exit", exited));
        child.kill();
        await gone;
      }
      await rm(root, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
    });

    test("a command answers the same from both services", async () => {
      const [first] = JSON.parse((await run(libraries[1]!, ["list", "--json"])).out).items;
      for (const args of [
        ["list", "--limit", "3"],
        ["list", "--kind", "note", "--json"],
        ["list", "--space", "Design References", "--since", "2020-01-01"],
        ["search", "kyoto", "--limit", "5"],
        ["get", first.id],
        ["get", "not-there"],
        ["spaces"],
        ["list", "--space", "not there"],
      ]) {
        const [typescript, rust] = await Promise.all(
          libraries.map(async (library) => {
            const answer = await run(library, args);
            // What to run next names the library.
            return { ...answer, out: answer.out.replaceAll(library, "library") };
          }),
        );
        expect(rust).toEqual(typescript!);
        expect(rust!.out + rust!.errors).not.toBe("");
      }
    });

    test("what is added is found, and a file comes back whole", async () => {
      for (const library of libraries) {
        const bytes = Buffer.from(Array.from({ length: 5000 }, (_, index) => index % 251));
        const path = join(root, "raw data.bin");
        await writeFile(path, bytes);
        const id = (await run(library, ["add", path])).out.replace("Saved: ", "").trim();
        const out = `${library}.bin`;
        expect(await run(library, ["file", id, "--out", out])).toMatchObject({ code: 0 });
        expect(await readFile(out)).toEqual(bytes);
        // It never writes over a file.
        expect((await run(library, ["file", id, "--out", out])).code).toBe(1);

        const note = ["add", "--note", "-", "--title", "Heron"];
        expect((await run(library, note, "by the canal\n")).out).toStartWith("Saved: ");
        expect((await run(library, note, "by the canal\n")).out).toStartWith("Already saved: ");
        const answer = await mcp(library, [
          call("list_items", { limit: 1, kind: "Note" }, current()),
          call("get_item_image", { id }, current()),
          call("save_to_library", { url: "http://127.0.0.1/" }, current()),
          call("save_to_library", { note: "a", quote: "b" }, current()),
        ]);
        expect(answer(0).result.structuredContent?.items).toMatchObject([{ title: "Heron" }]);
        expect(JSON.parse(answer(0).result.content![0]!.text)).toEqual(
          answer(0).result.structuredContent!,
        );
        for (const refused of [1, 2, 3]) expect(answer(refused).result.isError).toBe(true);
      }
    });
  });
});
