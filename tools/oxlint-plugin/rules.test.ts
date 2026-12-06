import { expect, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

type Diagnostic = {
  code: string;
  filename: string;
  message: string;
};

type LintOutput = {
  diagnostics: Diagnostic[];
};

const fixtures: Record<string, string> = {
  "color-bad.ts": `const solid = "#ff0088";
const shadow = \`rgba(0, 0, 0, 0.4)\`;
`,
  "color-good.ts": `const width = "24px";
const flavor = "plaintext";
`,
  "css-bad.ts": `import "./tokens.css";
`,
  "css-good.ts": `import "./tokens.ts";
`,
  "comments-bad.ts": `// Get user name
function getUserName() {}
`,
  "comments-good.ts": `// Chromium drops the first wheel event after capture.
function startDrag() {}
`,
  "suppression-bad.ts": `// oxlint-disable-next-line eslint/no-unused-vars
const unused = 1;
`,
  "suppression-good.ts": `// oxlint-disable-next-line eslint/no-unused-vars -- fixture keeps the binding unused.
const unused = 1;
`,
  "sleep-bun-bad.test.ts": `test("wait", async () => {
  await Bun.sleep(5);
});
`,
  "sleep-promise-bad.test.ts": `test("wait", async () => {
  await new Promise((resolve) => setTimeout(resolve, 5));
});
const pause = () => new Promise((r) => setTimeout(r, 5));
`,
  "sleep-good.test.ts": `test("wait", async () => {
  const exited = new Promise((resolve) => worker.once("exit", resolve));
  await exited;
});
const double = {
  recognize: async () => {
    await new Promise((resolve) => setTimeout(resolve, 5));
  },
};
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));
`,
  "sleep-outside-tests.ts": `const pause = () => new Promise((r) => setTimeout(r, 5));
`,
  "user-paths-posix-bad.ts": `const mac = "/Users/alice/library";
const linux = "/home/alice/library";
const template = \`/Users/alice/library\`;
`,
  "user-paths-windows-bad.ts": String.raw`const backslashes = "C:\\Users\\alice\\library";
const slashes = "C:/Users/alice/library";
`,
  "user-paths-good.ts": `const asset = "assets/items/1/cover.png";
const relative = "../home/demoLibrary";
const placeholder = "/Users/<name>/library";
`,
  "user-paths-ignored.test.ts": `const path = "/Users/alice/library";
`,
};

const pluginPath = fileURLToPath(new URL("./index.ts", import.meta.url)).replaceAll("\\", "/");
const oxlintPath = fileURLToPath(new URL("../../node_modules/oxlint/bin/oxlint", import.meta.url));

const lintFixtures = async () => {
  const directory = mkdtempSync(join(tmpdir(), "inkling-oxlint-rules-"));
  try {
    for (const [name, source] of Object.entries(fixtures))
      writeFileSync(join(directory, name), source);
    writeFileSync(
      join(directory, ".oxlintrc.json"),
      JSON.stringify({
        plugins: [],
        jsPlugins: [pluginPath],
        categories: { correctness: "off" },
        rules: {
          "inkling/no-color-literals": "error",
          "inkling/no-css-imports": "error",
          "inkling/no-low-value-comments": "error",
          "inkling/no-test-sleep": "error",
          "inkling/no-user-paths": "error",
          "inkling/require-suppression-reason": "error",
        },
      }),
    );
    const child = Bun.spawn([process.execPath, oxlintPath, "--format", "json", "."], {
      cwd: directory,
      stdout: "pipe",
      stderr: "pipe",
    });
    const [stdout, stderr, exitCode] = await Promise.all([
      new Response(child.stdout).text(),
      new Response(child.stderr).text(),
      child.exited,
    ]);
    if (stderr || !stdout) {
      throw new Error(`oxlint fixture run failed with ${exitCode}: ${stderr || "no JSON output"}`);
    }
    return JSON.parse(stdout) as LintOutput;
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
};

const lintResults = lintFixtures();

const baseName = (path: string) => path.split(/[\\/]/u).at(-1) ?? path;
const diagnosticsIn = (output: LintOutput, file: string) =>
  output.diagnostics.filter((diagnostic) => baseName(diagnostic.filename) === file);
const diagnosticsFor = (output: LintOutput, file: string, rule: string) =>
  diagnosticsIn(output, file).filter((diagnostic) => diagnostic.code === `inkling(${rule})`);

test("no-color-literals accepts plain strings and rejects color values", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "color-good.ts")).toEqual([]);
  expect(diagnosticsFor(output, "color-bad.ts", "no-color-literals")).toHaveLength(2);
}, 30_000);

test("no-css-imports accepts runtime imports and rejects stylesheets", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "css-good.ts")).toEqual([]);
  expect(diagnosticsFor(output, "css-bad.ts", "no-css-imports")).toHaveLength(1);
}, 30_000);

test("no-low-value-comments accepts a reason and rejects a restated name", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "comments-good.ts")).toEqual([]);
  expect(diagnosticsFor(output, "comments-bad.ts", "no-low-value-comments")).toHaveLength(1);
}, 30_000);

test("require-suppression-reason accepts a justified suppression and rejects a bare one", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "suppression-good.ts")).toEqual([]);
  expect(diagnosticsFor(output, "suppression-bad.ts", "require-suppression-reason")).toHaveLength(
    1,
  );
}, 30_000);

test("no-test-sleep accepts real signals and test-double timers but rejects sleeps", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "sleep-good.test.ts")).toEqual([]);
  expect(diagnosticsIn(output, "sleep-outside-tests.ts")).toEqual([]);
  expect(diagnosticsFor(output, "sleep-bun-bad.test.ts", "no-test-sleep")).toHaveLength(1);
  const wrappers = diagnosticsFor(output, "sleep-promise-bad.test.ts", "no-test-sleep");
  expect(wrappers).toHaveLength(2);
  expect(wrappers[0]?.message).toContain("job drain, lease state, or event");
}, 30_000);

test("no-user-paths accepts relative paths and rejects user home paths outside tests", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "user-paths-good.ts")).toEqual([]);
  expect(diagnosticsIn(output, "user-paths-ignored.test.ts")).toEqual([]);
  expect(diagnosticsFor(output, "user-paths-posix-bad.ts", "no-user-paths")).toHaveLength(3);
  expect(diagnosticsFor(output, "user-paths-windows-bad.ts", "no-user-paths")).toHaveLength(2);
}, 30_000);
