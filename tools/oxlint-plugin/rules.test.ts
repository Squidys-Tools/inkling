import { expect, test } from "bun:test";
import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { motionBudget } from "./motion-budget.ts";
import { typeScaleBaseline } from "./type-scale-baseline.ts";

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
const styles = stylex.create({
  edge: { borderColor: { default: "white", ":hover": "Gainsboro" } },
  lift: { boxShadow: \`0 0 0 1px black\` },
});
`,
  "color-good.ts": `const width = "24px";
const flavor = "plaintext";
const styles = stylex.create({
  clear: { color: "currentColor", backgroundColor: "transparent", borderColor: "inherit" },
  quote: { fontFamily: "Georgia, serif" },
});
const space = { color: "orange" };
`,
  "type-bad.tsx": `const styles = stylex.create({
  a: { fontSize: "12px" },
  b: { fontSize: { default: 14, ":hover": "clamp(9px, 2vw, 12px)" } },
});
`,
  "type-good.tsx": `const styles = stylex.create({
  a: { fontSize: text.sm, lineHeight: "16px" },
  b: { fontSize: "0.85em" },
  c: {
    // oxlint-disable-next-line inkling/type-scale -- fixture: a size the scale lacks.
    fontSize: 9,
  },
});
const label = { fontSize: 12 };
`,
  "type-baseline.tsx": `const styles = stylex.create({ a: { fontSize: 10 }, b: { fontSize: "10px" } });
`,
  "type-over-baseline.tsx": `const styles = stylex.create({ a: { fontSize: 10 }, b: { fontSize: "10px" } });
`,
  "type-under-baseline.tsx": `const styles = stylex.create({ a: { fontSize: 10 } });
`,
  "motion-bad.tsx": `import { animate } from "../cards/cardFx.ts";
const loop = () => requestAnimationFrame(loop);
const timer = window.setInterval(tick, 1000);
const run = animate(draw);
el.animate(frames, { duration: 900, iterations: Infinity });
const styles = stylex.create({
  spin: { animationName: spin, animationIterationCount: "infinite" },
});
`,
  "motion-good.tsx": `import { animate } from "./cardFx.ts";
const loop = () => requestAnimationFrame(loop);
const run = animate(draw);
el.animate(frames, { duration: 300 });
const styles = stylex.create({
  spin: {
    animationName: { default: spin, [reduced]: "none" },
    animationIterationCount: "infinite",
  },
  twice: { animationName: pulse, animationIterationCount: 2 },
});
`,
  "motion-under-budget.tsx": `const loop = () => requestAnimationFrame(loop);
`,
  "glass-bad.tsx": `const styles = stylex.create({ pill: { backdropFilter: "blur(20px)" } });
`,
  "glass-good.tsx": `const a = <Glass style={styles.pill} />;
const styles = stylex.create({ pill: { borderRadius: radius.panel } });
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
  "unique-control-bad.tsx": `const Panel = () => (
  <Section>
    <Row action={<Choice control="sidebar" />} />
    <Row action={<Choice control="sidebar" />} />
    {ready && <button data-control="sidebar" onClick={go} />}
  </Section>
);
`,
  "unique-control-good.tsx": `const Edit = () => {
  if (empty) return <button data-control="edit" onClick={go}>Add</button>;
  return (
    <>
      {busy ? <Choice control="cancel" /> : <button data-control="cancel" onClick={go} />}
      <button data-control="edit" onClick={go}>Edit</button>
    </>
  );
};
const Done = () => <Choice control="edit" />;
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
          "inkling/unique-control": "error",
          "inkling/no-color-literals": "error",
          "inkling/no-html-injection": "error",
          "inkling/no-css-imports": "error",
          "inkling/no-low-value-comments": "error",
          "inkling/no-test-sleep": "error",
          "inkling/require-suppression-reason": "error",
          "inkling/one-glass": "error",
          "inkling/type-scale": [
            "error",
            {
              baseline: {
                "type-baseline.tsx": 2,
                "type-over-baseline.tsx": 1,
                "type-under-baseline.tsx": 3,
              },
            },
          ],
          "inkling/motion-budget": [
            "error",
            {
              budget: {
                "motion-good.tsx": { frames: 1, cardLoop: 1, endless: 1, ends: "fixture" },
                "motion-under-budget.tsx": { frames: 2, ends: "fixture" },
              },
            },
          ],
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

test("no-color-literals accepts plain strings and rejects color values and named colors", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "color-good.ts")).toEqual([]);
  expect(diagnosticsFor(output, "color-bad.ts", "no-color-literals")).toHaveLength(5);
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

test("unique-control rejects two controls with one id on one screen, and allows branches", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "unique-control-good.tsx")).toEqual([]);
  expect(diagnosticsFor(output, "unique-control-bad.tsx", "unique-control")).toHaveLength(2);
}, 30_000);

test("type-scale rejects raw font sizes past a file's baseline and takes a reasoned exception", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "type-good.tsx")).toEqual([]);
  expect(diagnosticsIn(output, "type-baseline.tsx")).toEqual([]);
  expect(diagnosticsFor(output, "type-bad.tsx", "type-scale")).toHaveLength(3);
  expect(diagnosticsFor(output, "type-over-baseline.tsx", "type-scale")).toHaveLength(2);
  const stale = diagnosticsFor(output, "type-under-baseline.tsx", "type-scale");
  expect(stale).toHaveLength(1);
  expect(stale[0]?.message).toContain("from 3 to 1");
}, 30_000);

test("motion-budget rejects unlisted frame loops, timers and endless animations", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "motion-good.tsx")).toEqual([]);
  const bad = diagnosticsFor(output, "motion-bad.tsx", "motion-budget");
  // A frame request, a timer, a card-loop run, two endless animations, and one without reduced motion.
  expect(bad).toHaveLength(6);
  expect(bad.filter((diagnostic) => diagnostic.message.includes("reduced motion"))).toHaveLength(1);
  const stale = diagnosticsFor(output, "motion-under-budget.tsx", "motion-budget");
  expect(stale).toHaveLength(1);
  expect(stale[0]?.message).toContain("lower `frames`");
}, 30_000);

test("one-glass rejects a backdrop filter outside the Glass component", async () => {
  const output = await lintResults;
  expect(diagnosticsIn(output, "glass-good.tsx")).toEqual([]);
  expect(diagnosticsFor(output, "glass-bad.tsx", "one-glass")).toHaveLength(1);
}, 30_000);

test("budget and baseline entries name files that exist and still hold something", () => {
  const root = fileURLToPath(new URL("../../", import.meta.url));
  for (const [path, count] of Object.entries(typeScaleBaseline)) {
    expect(existsSync(join(root, path)), path).toBe(true);
    expect(count, path).toBeGreaterThan(0);
  }
  for (const [path, entry] of Object.entries(motionBudget)) {
    expect(existsSync(join(root, path)), path).toBe(true);
    const counts = [entry.frames, entry.intervals, entry.cardLoop, entry.endless];
    expect(
      counts.some((count) => (count ?? 0) > 0),
      path,
    ).toBe(true);
  }
});
