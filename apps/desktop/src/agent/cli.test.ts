import { expect, test } from "bun:test";
import { tmpdir } from "node:os";
import { join } from "node:path";

/** Runs one command against a library that is not there, and reads why it stopped. */
async function refusal(...args: string[]) {
  const command = Bun.spawn(
    [
      process.execPath,
      join(import.meta.dir, "cli.ts"),
      ...args,
      "--library-directory",
      join(tmpdir(), "inkling-no-such-library"),
    ],
    { stdout: "pipe", stderr: "pipe" },
  );
  const [errors, code] = await Promise.all([new Response(command.stderr).text(), command.exited]);
  expect(code).toBe(1);
  return errors;
}

test("an option a command would drop is refused", async () => {
  expect(await refusal("add", "--note", "kept", "--space", "Birds")).toContain(
    "inkling add does not take --space.",
  );
  expect(await refusal("get", "an-id", "--kind", "Note")).toContain("does not take --kind");
  expect(await refusal("add", "--quote", "words", "--title", "Mine")).toContain(
    "A quote takes no title.",
  );
  expect(await refusal("add", "--note", "kept", "--url", "https://example.com")).toContain(
    "Only a quote takes",
  );
});
