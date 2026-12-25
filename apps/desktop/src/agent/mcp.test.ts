import { expect, test } from "bun:test";
import { tmpdir } from "node:os";
import { join } from "node:path";

const tools = [
  "search_library",
  "list_items",
  "get_item",
  "get_item_image",
  "list_spaces",
  "save_to_library",
];

type Result = {
  protocolVersion?: string;
  tools?: { name: string }[];
  isError?: boolean;
  content?: { text: string }[];
};

const names = (result: Result) => result.tools?.map((tool) => tool.name);

/** Sends `inkling mcp` its requests, closes the input, and reads all it said. */
async function session(requests: object[]) {
  const server = Bun.spawn(
    [
      process.execPath,
      join(import.meta.dir, "cli.ts"),
      "mcp",
      "--library-directory",
      join(tmpdir(), "inkling-no-such-library"),
    ],
    { stdin: "pipe", stdout: "pipe", stderr: "pipe" },
  );
  for (const [index, request] of requests.entries())
    server.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: index, ...request })}\n`);
  await server.stdin.end();
  const [output, code] = await Promise.all([new Response(server.stdout).text(), server.exited]);
  // Every line has to be the protocol: one stray log line breaks a client.
  const answers = output
    .split("\n")
    .filter(Boolean)
    .map((line) => JSON.parse(line) as { id: number; result: Result });
  return { code, answers: answers.sort((left, right) => left.id - right.id) };
}

const listItems = { name: "list_items", arguments: {} };

test("the current protocol lists every tool and answers a failed one with why", async () => {
  const _meta = {
    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
    "io.modelcontextprotocol/clientInfo": { name: "test", version: "1" },
    "io.modelcontextprotocol/clientCapabilities": {},
  };
  const { code, answers } = await session([
    { method: "tools/list", params: { _meta } },
    { method: "tools/call", params: { ...listItems, _meta } },
    {
      method: "tools/call",
      params: { name: "list_items", arguments: { tag: "birds" }, _meta },
    },
  ]);
  expect(names(answers[0].result)).toEqual(tools);
  expect(answers[1].result.isError).toBe(true);
  expect(answers[1].result.content?.[0].text).toContain("There is no inkling library");
  // A filter there is no such thing as is refused, not ignored.
  expect(answers[2].result.content?.[0].text).toContain("tag");
  expect(code).toBe(0);
});

test("an AI app on an earlier protocol is served too", async () => {
  const { code, answers } = await session([
    {
      method: "initialize",
      params: {
        protocolVersion: "2025-11-25",
        capabilities: {},
        clientInfo: { name: "test", version: "1" },
      },
    },
    { method: "tools/list", params: {} },
  ]);
  expect(answers[0].result.protocolVersion).toBe("2025-11-25");
  expect(names(answers[1].result)).toEqual(tools);
  expect(code).toBe(0);
});
