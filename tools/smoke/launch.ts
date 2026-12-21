import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { connect, pageTarget } from "./cdp.ts";

// Launches the built app (or a packaged executable given as the first argument)
// against a scratch library, checks the page reached the library process, and reads the log for
// the launch, a page error, a killed worker and a second launch.
const executable = process.argv[2];
const port = 9300 + Math.floor(Math.random() * 500);
const dataDirectory = await mkdtemp(join(tmpdir(), "inkling-smoke-"));
// The electron package throws on import when installed with --ignore-scripts, as CI's packaging jobs do.
const command = executable
  ? [executable]
  : [(await import("electron")).default as unknown as string, "."];
const launch = () =>
  Bun.spawn(
    [
      ...command,
      `--user-data-dir=${dataDirectory}`,
      `--remote-debugging-port=${port}`,
      ...(process.platform === "linux" ? ["--no-sandbox"] : []),
    ],
    { stdout: "inherit", stderr: "inherit" },
  );
const readLog = () => readFile(join(dataDirectory, "logs", "inkling.log"), "utf8").catch(() => "");
async function logged(pattern: RegExp) {
  const deadline = Date.now() + 30_000;
  while (Date.now() < deadline) {
    const match = pattern.exec(await readLog());
    if (match) return match;
    await Bun.sleep(200);
  }
  throw new Error(`the log never matched ${pattern}`);
}
const app = launch();

try {
  const page = await connect(await pageTarget(port));
  const until = async (expression: string, what: string) => {
    const deadline = Date.now() + 30_000;
    while (Date.now() < deadline) {
      if (await page.evaluate<boolean>(expression)) return;
      await Bun.sleep(200);
    }
    const text = await page.evaluate<string>(`document.body?.innerText ?? ""`);
    throw new Error(`${what} never happened:\n${text}`);
  };
  const startEmpty = `document.querySelector('[data-control="welcome-start-empty"]')`;
  // A scratch library has not seen the welcome, so the library process's answer opens it.
  await until(`${startEmpty} !== null`, "the welcome opening");
  await until(`document.visibilityState === "visible"`, "the window showing");
  // A real click on Start empty, as a first-time user would leave the welcome.
  const { x, y } = await page.evaluate<{ x: number; y: number }>(
    `(() => { const r = ${startEmpty}.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`,
  );
  for (const type of ["mousePressed", "mouseReleased"])
    await page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
  await until(
    `${startEmpty} === null && /\\d+ items/.test(document.body?.innerText ?? "")`,
    "the library loading",
  );
  console.log("smoke: the page reached the library process and left the welcome for the library");

  for (const step of [
    /app {6}inkling started {2}at=\d+ms {2}version=\S+ {2}commit=\S+/u,
    /app {6}Electron ready {2}at=\d+ms/u,
    /library {2}library code loaded {2}at=\d+ms/u,
    /library {2}library database open {2}at=\d+ms/u,
    /worker {3}worker code loaded {2}at=\d+ms/u,
    /app {6}page loaded {2}at=\d+ms/u,
    /app {6}window shown {2}at=\d+ms/u,
    /app {6}first cards shown {2}at=\d+ms/u,
  ])
    await logged(step);
  await page.evaluate(
    `void setTimeout(() => { throw new Error("smoke error at https://private.example/kept") })`,
  );
  await logged(/error {2}page {5}page message.*\n.*smoke error at …/u);
  // The pid is the worker this launch started, read from this scratch library's own log.
  const [, worker] = await logged(/worker process started {2}at=\d+ms {2}pid=(\d+)/u);
  process.kill(Number(worker), "SIGKILL");
  await logged(/worker process stopped {2}code=[\s\S]*worker process started/u);
  // A second launch hands over to the running app and exits.
  await launch().exited;
  await logged(/opened again while running {2}took=\d+ms/u);
  const log = await readLog();
  if (/private\.example|kept/u.test(log)) throw new Error("the log holds a link from an error");
  page.close();
  console.log("smoke: the log has the launch, the page error, the lost worker and the second launch");
} finally {
  console.log(`smoke: the app's log\n${await readLog()}`);
  app.kill();
  await app.exited;
  // On Windows the library and worker processes outlive a killed main process for a
  // moment and hold their files, so a scratch folder left in the temp dir is no failure.
  await rm(dataDirectory, { recursive: true, force: true }).catch((error: unknown) =>
    console.warn(`smoke: left ${dataDirectory} behind:`, error),
  );
}
