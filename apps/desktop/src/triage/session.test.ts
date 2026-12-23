import { afterEach, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { writeTriageSession } from "./session.ts";

const roots: string[] = [];
afterEach(() => {
  for (const root of roots.splice(0)) rmSync(root, { recursive: true, force: true });
});

test("a session has the guide, the facts and the logs, and none of the library or its secrets", async () => {
  const library = mkdtempSync(join(tmpdir(), "inkling-library-"));
  roots.push(library);
  mkdirSync(join(library, "logs"));
  writeFileSync(join(library, "logs", "inkling.log"), "a line\n");
  writeFileSync(join(library, "logs", "notes.txt"), "not a log");
  writeFileSync(join(library, "library.sqlite3"), "not a database");
  writeFileSync(join(library, "pairing_token"), "secret-token");
  writeFileSync(
    join(library, "web-access.json"),
    JSON.stringify({ enabled: true, port: 1, token: "secret-token" }),
  );
  writeFileSync(join(library, "updates.json"), "{ broken");

  const directory = await writeTriageSession({
    version: "1.2.3",
    commit: "abc",
    isApp: true,
    launchedAs: "inkling",
    libraryDirectory: library,
    playbook: "the guide",
  });
  roots.push(directory);

  expect(readFileSync(join(directory, "PLAYBOOK.md"), "utf8")).toBe("the guide");
  expect(readdirSync(join(directory, "logs"))).toContain("inkling.log");
  expect(readdirSync(join(directory, "logs"))).not.toContain("notes.txt");
  const context = readFileSync(join(directory, "context.md"), "utf8");
  expect(context).toContain("inkling: 1.2.3, commit abc");
  expect(context).toContain("Web access: on; Reach from anywhere: off");
  expect(context).toContain("Update channel: its settings file cannot be read");
  // A library too broken to open is what triage is for.
  expect(context).toContain("The database cannot be opened");
  expect(context).not.toContain("secret-token");
});

test("a copy from npm goes on without a library, and does not pass for the app", async () => {
  const directory = await writeTriageSession({
    version: "9.9.9",
    commit: "abc",
    isApp: false,
    launchedAs: "npx inkling-app@latest",
    libraryDirectory: join(tmpdir(), "inkling-no-such-library"),
    playbook: "the guide",
  });
  roots.push(directory);
  const context = readFileSync(join(directory, "context.md"), "utf8");
  expect(context).toContain("- Installed inkling: ");
  expect(context).toContain("a separate copy, version 9.9.9");
  expect(context).not.toContain("inkling: 9.9.9");
  expect(context).toContain("There is no library folder");
});
