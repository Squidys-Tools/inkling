import { existsSync } from "node:fs";
import { mkdtemp, rm } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { connect, pageTarget } from "../smoke/cdp.ts";
import { benchMarker, generateLibrary } from "./library.ts";

const usage = `Usage: bun run bench speed [--library <folder from bench library>] [--items 2000]
  [--launches 7] [--executable <packaged app>] [--startup-only] [--keep]

Launches the built app against a generated library several times and prints the
median of each timing: launch to the first cards, first contentful and largest
contentful paint, scrolling the grid, and switching between
the library, the archive and Spaces. Lower is better.`;

const { values } = parseArgs({
  options: {
    library: { type: "string" },
    items: { type: "string", default: "2000" },
    launches: { type: "string", default: "7" },
    executable: { type: "string" },
    keep: { type: "boolean", default: false },
    "startup-only": { type: "boolean", default: false },
    help: { type: "boolean", default: false },
  },
});
if (values.help) {
  console.log(usage);
  process.exit(0);
}
const items = Number(values.items);
const launches = Number(values.launches);
if (!Number.isSafeInteger(items) || items < 1 || !Number.isSafeInteger(launches) || launches < 1)
  throw new Error(usage);
if (!values.executable && !existsSync("dist/desktop/main.mjs"))
  throw new Error("Build the app first: bun run build:app");

// Only a library this tool generated: the app writes to the library it opens.
let directory = values.library && resolve(values.library);
if (directory && !existsSync(join(directory, benchMarker)))
  throw new Error(`${directory} was not made by bun run bench library; refusing to open it.`);
const generated = !directory;
if (!directory) {
  directory = await mkdtemp(join(tmpdir(), "inkling-speed-"));
  console.log(`speed: generating ${items} items in ${directory}`);
  await generateLibrary({ directory, items });
}

const freePort = () =>
  new Promise<number>((done, fail) => {
    const server = createServer();
    server.once("error", fail);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      server.close(() => done(typeof address === "object" && address ? address.port : 0));
    });
  });

type Page = Awaited<ReturnType<typeof connect>>;

// Installed in the page as early as the bench can reach it. Records, in the page's
// own clock, the first frame with a card and the largest contentful paint.
const watcher = `(() => {
  if (location.protocol !== "app:") return false;
  if (window.__speed) return true;
  const speed = (window.__speed = { cards: undefined, lcp: undefined });
  new PerformanceObserver((list) => {
    for (const entry of list.getEntries()) speed.lcp = entry.startTime;
  }).observe({ type: "largest-contentful-paint", buffered: true });
  const look = () => {
    if (document.querySelector('[data-bench="card"]')) speed.cards = performance.now();
    else requestAnimationFrame(look);
  };
  speed.cardsEarly = Boolean(document.querySelector('[data-bench="card"]'));
  requestAnimationFrame(look);
  return true;
})()`;

/** Resolves in the page after `action` once the DOM has been still for `quiet` ms. */
const settleScript = (action: string, quiet = 250) => `new Promise((done) => {
  let last = performance.now();
  const started = last;
  const observer = new MutationObserver(() => (last = performance.now()));
  observer.observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true });
  ${action};
  const check = () => {
    const now = performance.now();
    if (now - last >= ${quiet} || now - started > 8000) {
      observer.disconnect();
      done(last - started);
    } else setTimeout(check, 20);
  };
  setTimeout(check, 20);
})`;

type Launch = Record<string, number>;

async function launchOnce(): Promise<Launch> {
  const port = await freePort();
  const electron = (await import("electron")).default as unknown as string;
  const command = values.executable ? [values.executable] : [electron, "."];
  const spawnedAt = performance.timeOrigin + performance.now();
  const app = Bun.spawn(
    [
      ...command,
      `--user-data-dir=${directory}`,
      `--remote-debugging-port=${port}`,
      ...(process.platform === "linux" ? ["--no-sandbox"] : []),
    ],
    { stdout: "ignore", stderr: "ignore" },
  );
  try {
    const page = await connect(await pageTarget(port, 60_000, 5));
    const deadline = Date.now() + 30_000;
    while (!(await page.evaluate<boolean>(watcher).catch(() => false))) {
      if (Date.now() > deadline) throw new Error("the page never ran the watcher");
      await Bun.sleep(2);
    }
    while (
      !(await page.evaluate<boolean>(`window.__speed?.cards !== undefined`).catch(() => false))
    ) {
      if (Date.now() > deadline) throw new Error("no card ever showed");
      await Bun.sleep(20);
    }
    // Thumbnails and fonts land after the first cards; LCP settles once they have.
    await Bun.sleep(2_500);
    const startup = await page.evaluate<{
      origin: number;
      fcp?: number;
      lcp?: number;
      cards: number;
      cardsEarly: boolean;
    }>(`(() => {
      const paint = performance.getEntriesByName("first-contentful-paint")[0];
      return { origin: performance.timeOrigin, fcp: paint?.startTime, ...window.__speed };
    })()`);
    if (startup.cardsEarly) throw new Error("the bench reached the page after its cards");
    const offset = startup.origin - spawnedAt;
    const result: Launch = {
      "launch to navigation": offset,
      "launch to first cards": offset + startup.cards,
    };
    if (startup.fcp !== undefined) result["launch to FCP"] = offset + startup.fcp;
    if (startup.lcp !== undefined) result["launch to LCP"] = offset + startup.lcp;
    if (!values["startup-only"]) Object.assign(result, await browse(page));
    page.close();
    return result;
  } finally {
    app.kill();
    await app.exited;
    // The library and worker processes close with the app; give them a moment to let go.
    await Bun.sleep(500);
  }
}

/** Main-thread time the renderer spent on its tasks, in ms, from CDP's performance metrics. */
async function busy(page: Page) {
  const { metrics } = await page.send<{ metrics: { name: string; value: number }[] }>(
    "Performance.getMetrics",
  );
  return (metrics.find((metric) => metric.name === "TaskDuration")?.value ?? 0) * 1000;
}

async function browse(page: Page): Promise<Launch> {
  const result: Launch = {};
  await page.send("Performance.enable");
  let mark = await busy(page);
  const cpu = async (name: string) => {
    const now = await busy(page);
    result[`${name} main-thread`] = now - mark;
    mark = now;
  };
  // Jumps the grid far down and back, timing each until the DOM is still again.
  const jumps: number[] = [];
  for (const fraction of [0.25, 0.5, 0.75, 1, 0.1, 0]) {
    jumps.push(
      await page.evaluate<number>(
        settleScript(
          `const grid = document.querySelector('[data-bench="grid"]');
           grid.scrollTop = (grid.scrollHeight - grid.clientHeight) * ${fraction}`,
        ),
      ),
    );
  }
  result["scroll jump (mean of 6)"] = jumps.reduce((a, b) => a + b, 0) / jumps.length;
  await cpu("scroll jumps");

  // A long smooth scroll: the mean and worst gap between animation frames.
  const frames = await page.evaluate<{
    mean: number;
    worst: number;
    over: number;
  }>(`new Promise((done) => {
    const grid = document.querySelector('[data-bench="grid"]');
    const gaps = [];
    let previous = performance.now();
    let running = true;
    const tick = (now) => {
      gaps.push(now - previous);
      previous = now;
      if (running) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    const end = (grid.scrollHeight - grid.clientHeight) * 0.6;
    const step = () => {
      grid.scrollTop += 60;
      if (grid.scrollTop < end) setTimeout(step, 8);
      else {
        running = false;
        gaps.shift();
        done({
          mean: gaps.reduce((a, b) => a + b, 0) / gaps.length,
          worst: Math.max(...gaps),
          over: gaps.filter((gap) => gap > 20).length,
        });
      }
    };
    step();
  })`);
  result["scroll frame mean"] = frames.mean;
  result["scroll frame worst"] = frames.worst;
  await cpu("smooth scroll");
  await page.evaluate(settleScript(`document.querySelector('[data-bench="grid"]').scrollTop = 0`));
  mark = await busy(page);

  // Switching views the way the sidebar does: the hash router moves between them.
  const spaces = await page.evaluate<string[]>(
    `[...new Set([...document.querySelectorAll('a[href*="/space/"]')].map((a) => a.getAttribute("href")))]`,
  );
  // Each Space twice, so a first visit and a return are measured apart, with Everything between.
  const views = ["#/archive", ...spaces, ...spaces].map((view) =>
    view.startsWith("#") ? view : `#${view.split("#")[1] ?? view}`,
  );
  const opened = new Set<string>();
  const switches = { first: [] as number[], again: [] as number[], everything: [] as number[] };
  const settleOn = (hash: string) =>
    page.evaluate<number>(settleScript(`location.hash = ${JSON.stringify(hash)}`));
  for (const view of views) {
    (opened.has(view) ? switches.again : switches.first).push(await settleOn(view));
    opened.add(view);
    switches.everything.push(await settleOn("#/"));
  }
  const mean = (values: number[]) => values.reduce((a, b) => a + b, 0) / values.length;
  result[`open a view (mean of ${switches.first.length})`] = mean(switches.first);
  result[`reopen a view (mean of ${switches.again.length})`] = mean(switches.again);
  result[`back to Everything (mean of ${switches.everything.length})`] = mean(switches.everything);
  await cpu("view switches");

  // Typing a search: from the last key until the results are still.
  result["search"] = await page.evaluate<number>(
    settleScript(
      `(() => {
      const input = document.querySelector('input[type="search"], input[placeholder]');
      const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
      set.call(input, "garden");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    })()`,
      600,
    ),
  );
  await cpu("search");
  return result;
}

const runs: Launch[] = [];
try {
  // The first launch warms the disk cache and is left out.
  await launchOnce();
  for (let run = 0; run < launches; run++) {
    runs.push(await launchOnce());
    process.stdout.write(".");
  }
  process.stdout.write("\n");
} finally {
  if (generated && !values.keep) await rm(directory, { recursive: true, force: true });
  else console.log(`speed: library kept at ${directory}`);
}

const median = (numbers: number[]) => {
  const sorted = [...numbers].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
};
const names = [...new Set(runs.flatMap((run) => Object.keys(run)))];
const width = Math.max(...names.map((name) => name.length));
for (const name of names) {
  const samples = runs.map((run) => run[name]).filter((value) => value !== undefined);
  console.log(
    `${name.padEnd(width)}  ${median(samples).toFixed(1).padStart(8)} ms  (min ${Math.min(...samples).toFixed(1)}, max ${Math.max(...samples).toFixed(1)}, n ${samples.length})`,
  );
}
console.log(`\n${generated ? `${items} generated items` : directory} on ${process.platform}.`);
