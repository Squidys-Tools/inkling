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
  "effect-fn-bad.ts": `const load = Effect.fn("load")(function* () {});
`,
  "effect-fn-good.ts": `const load = Effect.fnUntraced(function* () {});
const run = Effect.gen(function* () {});
const fn = other.fn;
`,
  "html-bad.ts": `el.innerHTML = html;
el.outerHTML = html;
el.insertAdjacentHTML("beforeend", html);
`,
  "html-good.ts": `const text = el.innerHTML;
el.textContent = html;
`,
  "control-bad.tsx": `const a = <button onClick={go} {...stylex.props(styles.a)}>Go</button>;
const b = <Button onClick={go}>Go</Button>;
const c = <select onChange={pick} />;
`,
  "control-good.tsx": `const a = <button data-control="go" onClick={go} {...stylex.props(styles.a)}>Go</button>;
const b = <Row control="settings" onClick={go} />;
const c = <button onClick={go} {...props} />;
const d = <input onChange={type} />;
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
          "inkling/effect-fn-untraced": "error",
          "inkling/named-control": "error",
          "inkling/no-color-literals": "error",
          "inkling/no-html-injection": "error",
          "inkling/no-css-imports": "error",
          "inkling/no-low-value-comments": "error",
          "inkling/no-test-sleep": "error",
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

test("effect-fn-untraced accepts fnUntraced and gen and rejects Effect.fn", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "effect-fn-good.ts")).toEqual([]);
  expect(diagnosticsFor(output, "effect-fn-bad.ts", "effect-fn-untraced")).toHaveLength(1);
}, 30_000);

test("no-html-injection accepts reading HTML and rejects writing it", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "html-good.ts")).toEqual([]);
  expect(diagnosticsFor(output, "html-bad.ts", "no-html-injection")).toHaveLength(3);
}, 30_000);

test("named-control accepts named or forwarded controls and rejects unnamed ones", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "control-good.tsx")).toEqual([]);
  expect(diagnosticsFor(output, "control-bad.tsx", "named-control")).toHaveLength(3);
}, 30_000);
